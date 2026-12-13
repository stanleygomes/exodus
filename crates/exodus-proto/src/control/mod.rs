//! The control connection (`/api/control`): requests, responses and events.
//!
//! I/O runs on two plain threads per connection (one reads, one writes), so
//! no async runtime is needed and a keystroke never waits behind a read.
//! Results come back through runtime-agnostic futures and channels.

pub mod session;
pub mod terminal;
pub mod view;
pub mod wire;

use std::collections::HashMap;
use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use async_channel::{Receiver, Sender};
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::endpoint::{Closer, Endpoint};
use crate::error::{Error, Result};
use crate::event::EventMsg;
use crate::ids::ClientId;
use crate::ws::frame::{self, Message};
use crate::ws::{self, WsConn};
pub use wire::{ClientInfo, Response, SeqGap};
use wire::{SeqTracker, ServerMsg};

/// Generous cap until the welcome tells the real limit.
const PRE_WELCOME_LIMIT: usize = 1 << 20;

/// What the event channel delivers.
#[derive(Debug, Clone, PartialEq)]
pub enum ControlEvent {
    /// A server event, in `seq` order.
    Event(EventMsg),
    /// Events went missing: re-read state (`session.view`) before trusting it.
    Gap(SeqGap),
    /// The connection ended; `Some((code, reason))` if the server sent a close.
    Closed(Option<(u16, String)>),
}

enum Outgoing {
    Text(String),
    Pong(Vec<u8>),
    Close,
}

type Pending = Mutex<HashMap<String, Sender<std::result::Result<Response, Error>>>>;

struct Shared {
    out: Sender<Outgoing>,
    pending: Pending,
    next_id: AtomicU64,
    closer: Closer,
    max_message: usize,
}

/// Handle to one control connection. Cheap to clone; all clones share it.
#[derive(Clone)]
pub struct Control {
    shared: Arc<Shared>,
    events: Receiver<ControlEvent>,
    endpoint: Endpoint,
    client_id: Option<ClientId>,
    reconnect_token: Option<String>,
    resumed: bool,
    api_revision: u32,
}

impl std::fmt::Debug for Control {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Control")
            .field("endpoint", &self.endpoint)
            .field("client_id", &self.client_id)
            .field("resumed", &self.resumed)
            .finish_non_exhaustive()
    }
}

impl Control {
    /// Connects and says hello (blocking; use [`Control::connect_async`] from a UI).
    pub fn connect(endpoint: &Endpoint, client: &ClientInfo) -> Result<Self> {
        Self::connect_with_token(endpoint, client, None)
    }

    /// Connects, sending a previous `reconnect_token` to continue that client.
    pub fn connect_with_token(
        endpoint: &Endpoint,
        client: &ClientInfo,
        reconnect_token: Option<&str>,
    ) -> Result<Self> {
        let connector = endpoint.connector();
        let mut conn = ws::connect(
            connector.as_ref(),
            "/api/control",
            wire::CONTROL_SUBPROTOCOL,
            PRE_WELCOME_LIMIT,
        )?;
        let hello = wire::hello_json(client, reconnect_token)?;
        frame::write_frame(&mut conn.writer, frame::OP_TEXT, hello.as_bytes())?;
        let welcome = match conn.reader.read_message()? {
            Message::Text(text) => wire::parse_welcome(&text)?,
            Message::Close(code, reason) => return Err(Error::Closed { code, reason }),
            other => return Err(Error::Protocol(format!("expected welcome, got {other:?}"))),
        };
        tracing::debug!(api = welcome.api_revision, client = ?welcome.client, "control welcome");
        Ok(Self::start(endpoint.clone(), conn, welcome))
    }

    /// Like [`Control::connect_with_token`], on a helper thread; works on any executor.
    pub fn connect_async(
        endpoint: Endpoint,
        client: ClientInfo,
        reconnect_token: Option<String>,
    ) -> impl Future<Output = Result<Self>> + Send + 'static {
        run_off_thread(move || {
            Self::connect_with_token(&endpoint, &client, reconnect_token.as_deref())
        })
    }

    fn start(endpoint: Endpoint, conn: WsConn, welcome: wire::Welcome) -> Self {
        let (out_tx, out_rx) = async_channel::unbounded();
        let (ev_tx, ev_rx) = async_channel::unbounded();
        let shared = Arc::new(Shared {
            out: out_tx,
            pending: Mutex::new(HashMap::new()),
            next_id: AtomicU64::new(1),
            closer: conn.closer.clone(),
            max_message: welcome.limits.max_message_bytes,
        });
        let WsConn {
            mut reader,
            writer,
            closer,
        } = conn;
        let read_shared = Arc::clone(&shared);
        spawn("rex-control-read", move || {
            let reason = read_loop(&mut reader, &read_shared, &ev_tx);
            shutdown(&read_shared, &ev_tx, reason);
        });
        spawn("rex-control-write", move || {
            write_loop(writer, &out_rx, &closer)
        });
        let (client_id, reconnect_token, resumed) = match welcome.client {
            Some(c) => (Some(c.id), Some(c.reconnect_token), c.resumed),
            None => (None, None, false),
        };
        Self {
            shared,
            events: ev_rx,
            endpoint,
            client_id,
            reconnect_token,
            resumed,
            api_revision: welcome.api_revision,
        }
    }

    /// Event stream. Drain it continuously; it ends after [`ControlEvent::Closed`].
    pub fn events(&self) -> Receiver<ControlEvent> {
        self.events.clone()
    }

    /// The endpoint this connection uses (data connections go to the same one).
    pub fn endpoint(&self) -> &Endpoint {
        &self.endpoint
    }

    /// Client ID from the welcome.
    pub fn client_id(&self) -> Option<&ClientId> {
        self.client_id.as_ref()
    }

    /// Token for [`Control::connect_with_token`] after a drop. Never log it.
    pub fn reconnect_token(&self) -> Option<&str> {
        self.reconnect_token.as_deref()
    }

    /// True when the server continued a previous client.
    pub fn resumed(&self) -> bool {
        self.resumed
    }

    /// Negotiated API revision.
    pub fn api_revision(&self) -> u32 {
        self.api_revision
    }

    /// Sends a request; the future resolves with its response.
    ///
    /// The request is queued at once (before the future is polled), so calls
    /// keep their order on the wire.
    pub fn request(
        &self,
        method: &str,
        payload: Value,
    ) -> impl Future<Output = Result<Response>> + Send + use<> {
        let rx = self.send_request(method, &payload);
        async move {
            match rx {
                Ok(rx) => rx.recv().await.map_err(|_| Error::Disconnected)?,
                Err(e) => Err(e),
            }
        }
    }

    /// [`Control::request`] decoding the payload into `T`.
    pub fn call<T: DeserializeOwned>(
        &self,
        method: &str,
        payload: Value,
    ) -> impl Future<Output = Result<T>> + Send + use<T> {
        let fut = self.request(method, payload);
        async move { Ok(serde_json::from_value(fut.await?.payload)?) }
    }

    fn send_request(
        &self,
        method: &str,
        payload: &Value,
    ) -> Result<Receiver<std::result::Result<Response, Error>>> {
        let id = self
            .shared
            .next_id
            .fetch_add(1, Ordering::Relaxed)
            .to_string();
        let json = wire::request_json(&id, method, payload)?;
        if json.len() > self.shared.max_message {
            return Err(Error::Protocol(format!(
                "request {method} exceeds message limit"
            )));
        }
        let (tx, rx) = async_channel::bounded(1);
        self.pending().insert(id.clone(), tx);
        if self.shared.out.try_send(Outgoing::Text(json)).is_err() {
            self.pending().remove(&id);
            return Err(Error::Disconnected);
        }
        Ok(rx)
    }

    fn pending(&self) -> std::sync::MutexGuard<'_, HashMap<String, PendingTx>> {
        self.shared
            .pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Closes with status 1000: the server ends this client at once.
    pub fn close(&self) {
        let _ = self.shared.out.try_send(Outgoing::Close);
    }

    /// Drops the socket without a close frame, as a network loss would. The
    /// server keeps the client for 60 s; continue it with the reconnect token.
    pub fn interrupt(&self) {
        self.shared.closer.close();
    }
}

type PendingTx = Sender<std::result::Result<Response, Error>>;

fn read_loop<R: std::io::Read>(
    reader: &mut frame::FrameReader<R>,
    shared: &Shared,
    events: &Sender<ControlEvent>,
) -> Option<(u16, String)> {
    let mut seq = SeqTracker::default();
    loop {
        match reader.read_message() {
            Ok(Message::Text(text)) => handle_text(&text, shared, events, &mut seq),
            Ok(Message::Ping(p)) => {
                let _ = shared.out.try_send(Outgoing::Pong(p));
            }
            Ok(Message::Binary(_)) => tracing::warn!("unexpected binary control message"),
            Ok(Message::Close(code, reason)) => return Some(server_closed(shared, code, reason)),
            Err(e) => {
                tracing::debug!(error = %e, "control connection ended");
                return None;
            }
        }
    }
}

fn server_closed(shared: &Shared, code: u16, reason: String) -> (u16, String) {
    tracing::info!(code, %reason, "server closed control connection");
    let _ = shared.out.try_send(Outgoing::Close);
    (code, reason)
}

fn handle_text(text: &str, shared: &Shared, events: &Sender<ControlEvent>, seq: &mut SeqTracker) {
    match wire::parse_server_msg(text) {
        Ok(ServerMsg::Response { id, result }) => deliver_response(shared, &id, result),
        Ok(ServerMsg::Event(ev)) => deliver_event(events, seq, ev),
        other => log_skipped(other),
    }
}

fn log_skipped(msg: Result<ServerMsg>) {
    let what = match msg {
        Ok(ServerMsg::Unknown(kind)) => format!("unknown message type {kind}"),
        Err(e) => format!("undecodable message: {e}"),
        Ok(_) => return,
    };
    tracing::debug!(%what, "skipping control message");
}

fn deliver_response(
    shared: &Shared,
    id: &str,
    result: std::result::Result<Response, crate::error::ServerError>,
) {
    let tx = shared
        .pending
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(id);
    let Some(tx) = tx else {
        tracing::warn!(%id, "response for unknown request");
        return;
    };
    let _ = tx.try_send(result.map_err(Error::Server));
}

fn deliver_event(events: &Sender<ControlEvent>, seq: &mut SeqTracker, ev: EventMsg) {
    if let Some(gap) = seq.observe(ev.seq) {
        tracing::warn!(?gap, "control event seq gap");
        let _ = events.try_send(ControlEvent::Gap(gap));
    }
    let _ = events.try_send(ControlEvent::Event(ev));
}

fn shutdown(shared: &Shared, events: &Sender<ControlEvent>, reason: Option<(u16, String)>) {
    // Close the queue first so no request can slip in after the clear below.
    shared.out.close();
    // Dropping the senders fails every in-flight request with Disconnected.
    shared
        .pending
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();
    let _ = events.try_send(ControlEvent::Closed(reason));
    events.close();
    shared.closer.close();
}

fn write_loop(
    mut writer: Box<dyn std::io::Write + Send>,
    out: &Receiver<Outgoing>,
    closer: &Closer,
) {
    while let Ok(msg) = out.recv_blocking() {
        let res = match &msg {
            Outgoing::Text(t) => frame::write_frame(&mut writer, frame::OP_TEXT, t.as_bytes()),
            Outgoing::Pong(p) => frame::write_frame(&mut writer, frame::OP_PONG, p),
            Outgoing::Close => {
                let _ = frame::write_frame(&mut writer, frame::OP_CLOSE, &1000u16.to_be_bytes());
                break;
            }
        };
        if let Err(e) = res {
            tracing::debug!(error = %e, "control write failed");
            break;
        }
    }
    out.close();
    closer.close();
}

/// Spawns a named thread; a spawn failure is logged (nothing else can be done).
pub(crate) fn spawn(name: &str, f: impl FnOnce() + Send + 'static) {
    if let Err(e) = thread::Builder::new().name(name.to_owned()).spawn(f) {
        tracing::error!(error = %e, thread = name, "could not spawn I/O thread");
    }
}

/// Runs blocking work on a helper thread and awaits it from any executor.
pub(crate) fn run_off_thread<T: Send + 'static>(
    f: impl FnOnce() -> Result<T> + Send + 'static,
) -> impl Future<Output = Result<T>> + Send + 'static {
    let (tx, rx) = async_channel::bounded(1);
    spawn("rex-connect", move || {
        let _ = tx.try_send(f());
    });
    async move { rx.recv().await.map_err(|_| Error::Disconnected)? }
}

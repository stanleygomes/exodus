//! Typed session, window, ownership and input requests.

use std::future::Future;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};

use super::Control;
pub use super::view::{BlockInfo, LayerView, LayoutNode, SessionView, Split, WindowView};
use crate::error::Result;
use crate::event::SessionSummary;
use crate::ids::{BlockId, ClientId, SessionId, WindowId};

/// Flavor of a plain shell terminal block.
pub const SHELL_FLAVOR: &str = "com.superlogical.terminal.shell";
/// Terminal data source and subprotocol.
pub const TERMINAL_DATA_REF: &str = "terminal";
/// Subprotocol of terminal data streams.
pub const TERMINAL_SUBPROTOCOL: &str = "rex.data.terminal.v1";

pub(crate) fn null_vec<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> std::result::Result<Vec<T>, D::Error> {
    Ok(Option::<Vec<T>>::deserialize(d)?.unwrap_or_default())
}

/// Which events `attach_all`/`bootstrap` subscribe to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EventScope {
    /// Every session event except `block_event` (attached sessions still send theirs).
    Session,
    /// Everything, including every `block_event`.
    All,
}

/// `session.own_block` mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OwnMode {
    /// Become owner now.
    Take,
    /// Become owner only if nobody owns it; queue otherwise.
    Request,
}

/// A session attached with its view.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct AttachedSession {
    /// The session.
    pub session: SessionSummary,
    /// Its view.
    pub view: SessionView,
}

/// A data ticket handed out by `bootstrap` or `data.connect`.
#[derive(Clone, PartialEq, Eq, Deserialize)]
pub struct DataTicket {
    /// Session of the block (bootstrap only).
    pub session_id: Option<SessionId>,
    /// Block (bootstrap only).
    pub block_id: Option<BlockId>,
    /// Single-use base64url ticket (secret).
    pub ticket: String,
    /// Validity in ms.
    #[serde(default)]
    pub expires_in_ms: u64,
}

impl std::fmt::Debug for DataTicket {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DataTicket")
            .field("block_id", &self.block_id)
            .finish_non_exhaustive()
    }
}

/// Result of `session.bootstrap`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Bootstrap {
    /// This connection's client ID.
    pub client_id: ClientId,
    /// Server status (raw).
    #[serde(default)]
    pub server_status: Value,
    /// `attach_all.sessions`.
    #[serde(default, deserialize_with = "sessions_of")]
    pub attach_all: Vec<SessionSummary>,
    /// Session picked by the server (when no IDs were named).
    pub selected_session: Option<AttachedSession>,
    /// Sessions attached from `attach_session_ids`.
    #[serde(default, deserialize_with = "null_vec")]
    pub attached_sessions: Vec<AttachedSession>,
    /// Tickets for visible terminal blocks.
    #[serde(default, deserialize_with = "null_vec")]
    pub data_tickets: Vec<DataTicket>,
    /// Response seq: apply only events with a higher seq on top.
    #[serde(skip)]
    pub seq: u64,
}

fn sessions_of<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<SessionSummary>, D::Error> {
    #[derive(Deserialize)]
    struct All {
        #[serde(default, deserialize_with = "null_vec")]
        sessions: Vec<SessionSummary>,
    }
    Ok(All::deserialize(d)?.sessions)
}

/// Result of `session.attach`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Attached {
    /// This connection's client ID.
    pub client_id: ClientId,
    /// The session view.
    pub view: SessionView,
    /// Response seq: apply only events with a higher seq on top.
    #[serde(skip)]
    pub seq: u64,
}

/// A window created by `session.create` or `session.new_window`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct NewWindow {
    /// Window ID.
    pub window_id: WindowId,
    /// Blocks created in it.
    #[serde(default, deserialize_with = "null_vec")]
    pub block_ids: Vec<BlockId>,
    /// View revision after the change.
    #[serde(default)]
    pub revision: u64,
}

/// Result of `session.create`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CreatedSession {
    /// New session.
    pub session_id: SessionId,
    /// Windows created with it.
    #[serde(default, deserialize_with = "null_vec")]
    pub initial_windows: Vec<NewWindow>,
}

/// Owner of one block after `own_block`/`disown_block`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct BlockOwner {
    /// Block.
    pub block_id: Option<BlockId>,
    /// Owner, if any.
    pub owner: Option<ClientId>,
}

#[derive(Deserialize)]
struct Blocks {
    #[serde(default, deserialize_with = "null_vec")]
    blocks: Vec<BlockOwner>,
}

#[derive(Deserialize)]
struct Revision {
    #[serde(default)]
    revision: u64,
}

/// A shell window layout; `options` are flavor options such as `{"shell": "/bin/sh"}`.
pub fn shell_layout(options: Option<Value>) -> Value {
    let mut block = json!({ "flavor": SHELL_FLAVOR });
    if let Some(opts) = options {
        block["options"] = opts;
    }
    json!({ "block": block })
}

impl Control {
    /// `session.list`.
    pub fn list_sessions(
        &self,
    ) -> impl Future<Output = Result<Vec<SessionSummary>>> + Send + use<> {
        let fut = self.call::<Value>("session.list", Value::Null);
        async move {
            Ok(null_vec(
                fut.await?.get("sessions").cloned().unwrap_or_default(),
            )?)
        }
    }

    /// `session.bootstrap` with terminal data tickets. `attach` = `None` lets the server pick.
    pub fn bootstrap(
        &self,
        scope: EventScope,
        attach: Option<Vec<SessionId>>,
    ) -> impl Future<Output = Result<Bootstrap>> + Send + use<> {
        let mut payload = json!({
            "event_scope": scope,
            "data_tickets": [{
                "creator_name": crate::event::block::TERMINAL_CREATOR,
                "data_ref_id": TERMINAL_DATA_REF,
                "subprotocol": TERMINAL_SUBPROTOCOL,
            }],
        });
        if let Some(ids) = attach {
            payload["attach_session_ids"] = json!(ids);
        }
        let fut = self.request("session.bootstrap", payload);
        async move {
            let resp = fut.await?;
            let mut b: Bootstrap = serde_json::from_value(resp.payload)?;
            b.seq = resp.seq;
            Ok(b)
        }
    }

    /// `session.attach`: events of that session start flowing.
    pub fn attach(
        &self,
        session: &SessionId,
    ) -> impl Future<Output = Result<Attached>> + Send + use<> {
        let fut = self.request("session.attach", json!({ "session_id": session }));
        async move {
            let resp = fut.await?;
            let mut a: Attached = serde_json::from_value(resp.payload)?;
            a.seq = resp.seq;
            Ok(a)
        }
    }

    /// `session.attach_all`: watch the whole server.
    pub fn attach_all(
        &self,
        scope: EventScope,
    ) -> impl Future<Output = Result<Vec<SessionSummary>>> + Send + use<> {
        let fut = self.call::<Value>("session.attach_all", json!({ "event_scope": scope }));
        async move {
            Ok(null_vec(
                fut.await?.get("sessions").cloned().unwrap_or_default(),
            )?)
        }
    }

    /// `session.detach`.
    pub fn detach(&self, session: &SessionId) -> impl Future<Output = Result<()>> + Send + use<> {
        self.unit("session.detach", json!({ "session_id": session }))
    }

    /// `session.view`.
    pub fn view(
        &self,
        session: &SessionId,
    ) -> impl Future<Output = Result<SessionView>> + Send + use<> {
        self.call("session.view", json!({ "session_id": session }))
    }

    /// `session.create`; `windows` are layouts (see [`shell_layout`]).
    pub fn create_session(
        &self,
        label: &str,
        windows: Vec<Value>,
    ) -> impl Future<Output = Result<CreatedSession>> + Send + use<> {
        let initial: Vec<Value> = windows
            .into_iter()
            .map(|l| json!({ "layout": self.dress(l) }))
            .collect();
        self.call(
            "session.create",
            json!({ "label": label, "initial_windows": initial }),
        )
    }

    /// `session.destroy`.
    pub fn destroy_session(
        &self,
        session: &SessionId,
    ) -> impl Future<Output = Result<()>> + Send + use<> {
        self.unit("session.destroy", json!({ "session_id": session }))
    }

    /// `session.new_window` with `layout` (see [`shell_layout`]).
    pub fn new_window(
        &self,
        session: &SessionId,
        label: Option<&str>,
        layout: Value,
    ) -> impl Future<Output = Result<NewWindow>> + Send + use<> {
        let mut payload = json!({ "session_id": session, "layout": self.dress(layout) });
        if let Some(label) = label {
            payload["window_label"] = json!(label);
        }
        self.call("session.new_window", payload)
    }

    /// `session.close_window`; returns the new view revision.
    pub fn close_window(
        &self,
        session: &SessionId,
        window: &WindowId,
    ) -> impl Future<Output = Result<u64>> + Send + use<> {
        self.revision(
            "session.close_window",
            json!({ "session_id": session, "window_id": window }),
        )
    }

    /// `session.move_window` before `before` (`None` = last); returns the revision.
    pub fn move_window(
        &self,
        session: &SessionId,
        window: &WindowId,
        before: Option<&WindowId>,
    ) -> impl Future<Output = Result<u64>> + Send + use<> {
        self.revision(
            "session.move_window",
            json!({ "session_id": session, "window_id": window, "before_window_id": before }),
        )
    }

    /// `session.transfer_window`: moves the window, its blocks still
    /// running, to `to` before `before` (`None` = last). Streams of its
    /// blocks end and must be opened again through `to`. Returns the
    /// revision of the session it left.
    pub fn transfer_window(
        &self,
        session: &SessionId,
        window: &WindowId,
        to: &SessionId,
        before: Option<&WindowId>,
    ) -> impl Future<Output = Result<u64>> + Send + use<> {
        self.revision(
            "session.transfer_window",
            json!({
                "session_id": session, "window_id": window,
                "to_session_id": to, "before_window_id": before, "focus": true,
            }),
        )
    }

    /// `session.focus_window`; returns the revision.
    pub fn focus_window(
        &self,
        session: &SessionId,
        window: &WindowId,
    ) -> impl Future<Output = Result<u64>> + Send + use<> {
        self.revision(
            "session.focus_window",
            json!({ "session_id": session, "window_id": window }),
        )
    }

    /// `session.own_block`: the block's size then follows this client.
    pub fn own_block(
        &self,
        session: &SessionId,
        blocks: &[BlockId],
        mode: OwnMode,
    ) -> impl Future<Output = Result<Vec<BlockOwner>>> + Send + use<> {
        let p = json!({ "session_id": session, "block_ids": blocks, "mode": mode });
        let fut = self.call::<Blocks>("session.own_block", p);
        async move { Ok(fut.await?.blocks) }
    }

    /// `session.disown_block`.
    pub fn disown_block(
        &self,
        session: &SessionId,
        blocks: &[BlockId],
    ) -> impl Future<Output = Result<Vec<BlockOwner>>> + Send + use<> {
        let p = json!({ "session_id": session, "block_ids": blocks });
        let fut = self.call::<Blocks>("session.disown_block", p);
        async move { Ok(fut.await?.blocks) }
    }

    fn unit(
        &self,
        method: &str,
        payload: Value,
    ) -> impl Future<Output = Result<()>> + Send + use<> {
        let fut = self.request(method, payload);
        async move { fut.await.map(|_| ()) }
    }

    fn revision(
        &self,
        method: &str,
        payload: Value,
    ) -> impl Future<Output = Result<u64>> + Send + use<> {
        let fut = self.call::<Revision>(method, payload);
        async move { Ok(fut.await?.revision) }
    }
}

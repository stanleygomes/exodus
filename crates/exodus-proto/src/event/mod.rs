//! Control-connection events, typed. Unknown names never fail: they become
//! `Unknown { name, raw }` (the API's forward-compat rule).

pub mod block;
pub mod ports;

use serde::Deserialize;
use serde_json::Value;

use crate::ids::{BlockId, ClientId, SessionId, WindowId};
pub use block::BlockEvent;
pub use ports::{ListeningPort, TerminalPorts};

/// One event message, with its per-connection sequence number.
#[derive(Debug, Clone, PartialEq)]
pub struct EventMsg {
    /// Position on this connection: 1, 2, 3... with no gaps.
    pub seq: u64,
    /// The event.
    pub event: Event,
}

/// A server-level event.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", content = "payload", rename_all = "snake_case")]
pub enum Event {
    /// A session was created.
    SessionCreated {
        /// The new session.
        session: SessionSummary,
    },
    /// A session was destroyed.
    SessionDestroyed {
        /// Destroyed session.
        session_id: SessionId,
    },
    /// A session moved in the `session.list` order.
    SessionMoved {
        /// Session that moved.
        session_id: SessionId,
        /// Session now right after it; `None` when it is last.
        before_session_id: Option<SessionId>,
    },
    /// Something happened inside a session.
    #[serde(skip)]
    Session {
        /// Where it happened.
        session_id: SessionId,
        /// What happened.
        event: SessionEvent,
    },
    /// An event this client doesn't type.
    #[serde(skip)]
    Unknown {
        /// Event name.
        name: String,
        /// Raw `payload`.
        raw: Value,
    },
}

/// Entry of `session.list` / `attach_all`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SessionSummary {
    /// Session ID.
    pub session_id: SessionId,
    /// Label.
    #[serde(default)]
    pub label: String,
}

/// An event inside a session (`session_event`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", content = "payload", rename_all = "snake_case")]
pub enum SessionEvent {
    /// A window (tab) was added.
    WindowCreated {
        /// New window.
        window_id: WindowId,
        /// Its label.
        #[serde(default)]
        label: String,
    },
    /// A window left the session.
    WindowClosed {
        /// Closed window.
        window_id: WindowId,
    },
    /// A window was renamed.
    WindowLabelChanged {
        /// Window.
        window_id: WindowId,
        /// New label.
        #[serde(default)]
        label: String,
    },
    /// The active window changed; `None` when no windows remain.
    ActiveWindowChanged {
        /// New active window.
        window_id: Option<WindowId>,
    },
    /// A block joined the session.
    BlockCreated {
        /// New block.
        block_id: BlockId,
    },
    /// A block closed.
    BlockClosed {
        /// Closed block.
        block_id: BlockId,
    },
    /// A block's owner (who sets its size) changed.
    BlockOwnerChanged {
        /// Block.
        block_id: BlockId,
        /// New owner, if any.
        owner: Option<ClientId>,
        /// Previous owner, if any.
        previous: Option<ClientId>,
        /// `create`, `take`, `request`, `disown`, `lost`, `disconnect`, `restore`.
        reason: Option<String>,
    },
    /// The session view changed: re-fetch `session.view` if newer.
    SessionViewChanged {
        /// New revision.
        revision: u64,
    },
    /// The session was renamed.
    SessionLabelChanged {
        /// New label.
        #[serde(default)]
        label: String,
    },
    /// A client attached to the session.
    ClientConnected {
        /// Client.
        client_id: ClientId,
    },
    /// A client detached.
    ClientDisconnected {
        /// Client.
        client_id: ClientId,
    },
    /// A block sent an event of its own.
    #[serde(skip)]
    Block {
        /// Block.
        block_id: BlockId,
        /// Creator, such as `com.superlogical.terminal`.
        creator_name: Option<String>,
        /// The event.
        event: BlockEvent,
    },
    /// An event this client doesn't type.
    #[serde(skip)]
    Unknown {
        /// Event name.
        name: String,
        /// Raw `payload`.
        raw: Value,
    },
}

#[derive(Deserialize)]
struct Tagged {
    #[serde(rename = "type")]
    name: String,
    #[serde(default)]
    payload: Value,
}

#[derive(Deserialize)]
struct SessionEnvelope {
    session_id: SessionId,
    event: Tagged,
}

#[derive(Deserialize)]
struct BlockEnvelope {
    block_id: BlockId,
    creator_name: Option<String>,
    name: String,
    payload: Option<Value>,
}

impl Event {
    /// Parses the `payload` of an `event` message (`{type, payload}`).
    pub fn parse(value: &Value) -> Self {
        let Ok(tagged) = Tagged::deserialize(value) else {
            return unknown_event(String::new(), value);
        };
        if tagged.name == "session_event" {
            return match SessionEnvelope::deserialize(&tagged.payload) {
                Ok(env) => Self::Session {
                    session_id: env.session_id,
                    event: SessionEvent::parse(&env.event),
                },
                Err(_) => unknown_event(tagged.name, &tagged.payload),
            };
        }
        Self::deserialize(value).unwrap_or_else(|_| unknown_event(tagged.name, &tagged.payload))
    }
}

impl SessionEvent {
    fn parse(tagged: &Tagged) -> Self {
        if tagged.name == "block_event" {
            return match BlockEnvelope::deserialize(&tagged.payload) {
                Ok(b) => Self::Block {
                    event: BlockEvent::parse(
                        b.creator_name.as_deref(),
                        &b.name,
                        b.payload.as_ref(),
                    ),
                    block_id: b.block_id,
                    creator_name: b.creator_name,
                },
                Err(_) => Self::Unknown {
                    name: tagged.name.clone(),
                    raw: tagged.payload.clone(),
                },
            };
        }
        let mut content = tagged.payload.clone();
        if content.is_null() {
            content = Value::Object(Default::default());
        }
        let v = serde_json::json!({ "type": tagged.name, "payload": content });
        Self::deserialize(&v).unwrap_or_else(|_| Self::Unknown {
            name: tagged.name.clone(),
            raw: tagged.payload.clone(),
        })
    }
}

fn unknown_event(name: String, raw: &Value) -> Event {
    tracing::debug!(%name, "untyped control event");
    Event::Unknown {
        name,
        raw: raw.clone(),
    }
}

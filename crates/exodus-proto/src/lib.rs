//! Rex server protocol (control + data stream) for Exodus.
//!
//! No UI, no GPU, no async runtime. I/O runs on plain background threads;
//! results come back as runtime-agnostic futures and `async-channel`
//! receivers, so GPUI (or anything else) can await them. See `README.md`.
//!
//! - [`Control`]: one per server. Requests ([`Control::request`] and typed
//!   helpers), events ([`Control::events`]) with `seq` gap detection.
//! - [`DataStream`]: one per visible terminal. Yields [`DataEvent`]s and
//!   resumes by itself after a dropped connection.
//! - [`Endpoint`]: where the server is (Unix socket, or HTTPS over TLS).

pub mod control;
pub mod data;
pub mod endpoint;
pub mod error;
pub mod event;
pub mod ids;
mod ws;

pub use control::session::{
    Attached, AttachedSession, BlockInfo, BlockOwner, Bootstrap, CreatedSession, DataTicket,
    EventScope, LayoutNode, NewWindow, OwnMode, SessionView, WindowView, shell_layout,
};
pub use control::terminal::{KeyInput, ThemeColors};
pub use control::tunnel::{
    BlockSummary, ClientSelf, ClientSummary, DIAL_FLAVOR, TUNNEL_CREATOR, TunnelInfo,
};
pub use control::{ClientInfo, Control, ControlEvent, Response, SeqGap};
pub use data::fs::TarShape;
pub use data::tunnel::Forward;
pub use data::upload::{BatchSlot, UploadSource, UploadTicket};
pub use data::{DataEvent, DataStream, StreamEnd, Theme};
pub use endpoint::Endpoint;
pub use error::{Error, ErrorKind, RejectReason, Result, ServerError};
pub use event::{
    BlockEvent, Event, EventMsg, ListeningPort, SessionEvent, SessionSummary, TerminalPorts,
};
pub use ids::{BlockId, ClientId, LayerId, SessionId, WindowId};

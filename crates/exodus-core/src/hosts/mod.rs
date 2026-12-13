//! Hosts synchronized with the main Rex server (PLAN.md section 7.4).
//!
//! The main server is the source of truth: the app lists with `hosts.list`,
//! reacts to `hosts_changed`, and sends `hosts.put` / `hosts.remove`. This
//! module holds the logic only (no I/O):
//!
//! - [`Host`]: a host as the server returns it. Fields this client does not
//!   know are kept in [`Host::extra`] and sent back untouched on `put`.
//! - [`diff`]: what changed between two lists.
//! - [`HostSync`]: the cached list (what `config.toml` stores, as
//!   [`HostCache`]), applying remote lists and turning local edits into
//!   [`HostOp`]s. Local edits never touch the cache: only the server's answer
//!   does, so the cache cannot drift from the source.
//!
//! The model is defined here because `exodus-proto` has no host type yet.
//! Only `id`, `name`, `icon` and `source` are typed (the fields PLAN.md names);
//! everything else, such as the address, lives in `extra`.

mod diff;
mod model;
mod sync;

pub use diff::{HostDiff, diff};
pub use model::Host;
pub use sync::{HostCache, HostOp, HostSync};

/// Errors from host synchronization.
#[derive(Debug, thiserror::Error)]
pub enum HostError {
    /// The host is declared in the server's `init.lua` (`source` set).
    #[error("host {0:?} is read-only (declared in the server config)")]
    ReadOnly(String),
    /// No host with this id in the cached list.
    #[error("unknown host {0:?}")]
    Unknown(String),
    /// The `hosts_changed` payload is not a host list; list again instead.
    #[error("malformed hosts payload: {0}")]
    Malformed(#[from] serde_json::Error),
}

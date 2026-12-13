//! Hosts synchronized with the main Rex server (PLAN.md section 7.4).
//!
//! The main server is the source of truth. This module holds the logic only
//! (no I/O); the app makes the calls:
//!
//! 1. `hosts.list` → [`HostSync::apply_list`]: adopts the list and its
//!    `hash`, returns a [`HostDiff`].
//! 2. `hosts_changed` event → [`HostSync::on_hosts_changed`]: the event only
//!    carries the new `hash`; when it differs from the cached one, list again.
//! 3. A local edit ([`HostEdit`]) → [`HostSync::resolve`] → a [`HostOp`]
//!    (method + payload). The answer goes to [`HostSync::apply_put`] /
//!    [`HostSync::apply_remove`], which patch the cache and mark the hash as
//!    unknown, so the `hosts_changed` that follows brings the real list.
//!
//! The hash: `hosts.list`, `hosts.put`, `hosts.remove` and `hosts_changed`
//! report the same value for the same list. `hosts.put` and `hosts.remove`
//! take no expected hash, so there is no compare-and-swap; the hash only
//! says whether the cached list is current. The server answers `conflict`
//! when a label is already used (or its store is broken): list again,
//! apply, and [`HostSync::resolve`] the same edit, which then fails locally
//! with [`HostError::LabelTaken`] if the clash is real.
//!
//! [`Host`] types every documented field; others are kept in
//! [`Host::extra`] and sent back untouched on `hosts.put`. Declared hosts
//! (`source` set) are read-only here, per PLAN 7.4, although the server
//! would accept a put that overrides one.

mod diff;
mod edit;
mod model;
mod sync;

pub use diff::{HostDiff, diff};
pub use edit::{HostEdit, HostOp, MAX_LABEL_CHARS};
pub use model::{Host, HostDiagnostic, HostList, HostsChanged, PutResult, RemoveResult};
pub use sync::{HostCache, HostSync};

/// Errors from host synchronization.
#[derive(Debug, thiserror::Error)]
pub enum HostError {
    /// The host is declared in the server's config file (`source` set).
    #[error("host {0:?} is read-only (declared in the server config)")]
    ReadOnly(String),
    /// No host with this id in the cached list.
    #[error("unknown host {0:?}")]
    Unknown(String),
    /// The label breaks the server's rules.
    #[error("invalid label: {0}")]
    InvalidLabel(&'static str),
    /// Another host already uses this label (ignoring case).
    #[error("label {label:?} is already used by host {by:?}")]
    LabelTaken {
        /// The label asked for.
        label: String,
        /// Host that has it.
        by: String,
    },
    /// The host has no endpoint.
    #[error("a host needs at least one endpoint")]
    NoEndpoints,
    /// A payload does not have the documented shape.
    #[error("malformed hosts payload: {0}")]
    Malformed(#[from] serde_json::Error),
}

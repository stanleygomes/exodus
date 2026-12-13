//! Local edits and the checks the server would make, done before sending.

use serde_json::{Value, json};

use super::{Host, HostError};

/// Longest label the server accepts, in characters.
pub const MAX_LABEL_CHARS: usize = 64;

/// What the user wants, independent of the list it was made against.
///
/// Kept as an intent so it can be applied again to a fresh list after the
/// server answers `conflict` (see [`super::HostSync::resolve`]).
#[derive(Debug, Clone, PartialEq)]
pub enum HostEdit {
    /// Add a host, or replace the one with the same `id`.
    Put(Box<Host>),
    /// Change the `label` of a host; every other field is kept.
    Rename {
        /// Host to rename.
        id: String,
        /// New label.
        label: String,
    },
    /// Remove a host.
    Remove(String),
}

/// A call to send to the main server.
#[derive(Debug, Clone, PartialEq)]
pub enum HostOp {
    /// `hosts.put` with the full host, unknown fields included.
    Put(Box<Host>),
    /// `hosts.remove` for this host ID.
    Remove(String),
}

impl HostOp {
    /// Control API method name.
    pub fn method(&self) -> &'static str {
        match self {
            Self::Put(_) => "hosts.put",
            Self::Remove(_) => "hosts.remove",
        }
    }

    /// Request payload; `hosts.put` leaves out the server-set fields.
    pub fn payload(&self) -> Result<Value, HostError> {
        Ok(match self {
            Self::Put(host) => json!({ "host": serde_json::to_value(host.for_put())? }),
            Self::Remove(id) => json!({ "id": id }),
        })
    }
}

/// Checks `host` against `others` the way `hosts.put` does: label rules,
/// unique label ignoring case (the host itself excluded), one endpoint at least.
pub fn validate(host: &Host, others: &[Host]) -> Result<(), HostError> {
    check_fields(host)?;
    check_unique(host, others)
}

/// Label rules and at least one endpoint, without looking at other hosts.
pub fn check_fields(host: &Host) -> Result<(), HostError> {
    check_label(&host.label)?;
    if host.endpoints.iter().all(|e| e.trim().is_empty()) {
        return Err(HostError::NoEndpoints);
    }
    Ok(())
}

/// No two hosts in `list` share a label, ignoring case.
pub fn check_list(list: &[Host]) -> Result<(), HostError> {
    for (i, host) in list.iter().enumerate() {
        check_unique(host, &list[i + 1..])?;
    }
    Ok(())
}

fn check_unique(host: &Host, others: &[Host]) -> Result<(), HostError> {
    let wanted = host.label.to_lowercase();
    let clash = others
        .iter()
        .filter(|h| host.id.is_empty() || h.id != host.id)
        .find(|h| h.label.to_lowercase() == wanted);
    match clash {
        Some(h) => Err(HostError::LabelTaken {
            label: host.label.clone(),
            by: h.id.clone(),
        }),
        None => Ok(()),
    }
}

fn check_label(label: &str) -> Result<(), HostError> {
    let reason = if label.is_empty() {
        "empty"
    } else if label.trim() != label {
        "starts or ends with white space"
    } else if label.chars().count() > MAX_LABEL_CHARS {
        "longer than 64 characters"
    } else {
        return Ok(());
    };
    Err(HostError::InvalidLabel(reason))
}

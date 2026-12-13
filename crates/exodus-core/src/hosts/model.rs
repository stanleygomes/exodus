//! Host model and the payloads of `hosts.list`, `hosts.put` and `hosts.remove`.

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

/// A host as the server stores it.
///
/// Every documented field is typed; anything else lands in [`Host::extra`]
/// and goes back to the server untouched on `hosts.put`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Host {
    /// `host:<uuid>`, chosen by whoever adds the host. Empty = let the
    /// server create one on `hosts.put`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    /// Name the user connects by; unique in the list, ignoring case.
    pub label: String,
    /// Addresses to try, in order (`name.example.ts.net`, `10.0.0.2:7297`).
    #[serde(default, deserialize_with = "null_as_empty")]
    pub endpoints: Vec<String>,
    /// Icon name shown next to the label; the server does not interpret it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// The host's own `host_id` (from its `server.status`), when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_id: Option<String>,
    /// Device or client that added the host; display only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added_from: Option<String>,
    /// RFC 3339 time of the last change. Set by the server.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
    /// `file:line` of the config declaration. Set by the server; absent for
    /// hosts added with `hosts.put`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Every other field, kept verbatim so `hosts.put` sends them back.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Host {
    /// True if the host is declared in the server's config file.
    pub fn is_declared(&self) -> bool {
        self.source.as_deref().is_some_and(|s| !s.is_empty())
    }

    /// The host as `hosts.put` should carry it: without the fields only the
    /// server sets (`updated_at`, `source`). Unknown fields stay.
    pub fn for_put(&self) -> Self {
        Self {
            updated_at: None,
            source: None,
            ..self.clone()
        }
    }
}

/// A warning from `hosts.list` about a declared host. Not covered by the hash.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HostDiagnostic {
    /// `warning` or `error`; show anything else as a warning.
    pub severity: String,
    /// Ready-to-show text. Never parse it.
    pub message: String,
    /// `file:line`, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Other fields (`action`, `key`, `mode`...), kept for display.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl HostDiagnostic {
    /// True for `error`; unknown severities count as warnings.
    pub fn is_error(&self) -> bool {
        self.severity == "error"
    }
}

/// Result of `hosts.list`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct HostList {
    /// Every host, sorted by label (ignoring case), then id.
    #[serde(default, deserialize_with = "null_as_empty")]
    pub hosts: Vec<Host>,
    /// Version of this list; `hosts.put`, `hosts.remove` and `hosts_changed`
    /// report the same value for the same list.
    pub hash: String,
    /// Problems with declared hosts.
    #[serde(default, deserialize_with = "null_as_empty")]
    pub diagnostics: Vec<HostDiagnostic>,
}

/// Result of `hosts.put`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PutResult {
    /// The host as stored, with its `id` and `updated_at`.
    pub host: Host,
    /// Version of the list after the call.
    pub hash: String,
}

/// Result of `hosts.remove`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RemoveResult {
    /// False when there was nothing to remove.
    pub removed: bool,
    /// Version of the list after the call.
    pub hash: String,
}

/// Payload of the `hosts_changed` event: only the new hash, not the list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HostsChanged {
    /// Version of the list now on the server.
    pub hash: String,
}

/// The API sends `null` for empty arrays; read it as an empty `Vec`.
fn null_as_empty<'de, D, T>(de: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Ok(Option::<Vec<T>>::deserialize(de)?.unwrap_or_default())
}

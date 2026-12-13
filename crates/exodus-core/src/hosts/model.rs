//! Host model.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// A host as returned by `hosts.list`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Host {
    /// Stable host ID.
    pub id: String,
    /// Display name.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Icon name (laptop/server), shared with the other clients.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Set when the host is declared in the server's `init.lua`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Value>,
    /// Every other field, kept verbatim so `put` sends them back.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Host {
    /// True if the host comes from the server's config file: not editable.
    pub fn is_read_only(&self) -> bool {
        match &self.source {
            None | Some(Value::Null) => false,
            Some(Value::String(s)) => !s.is_empty(),
            Some(_) => true,
        }
    }
}

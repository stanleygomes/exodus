//! Cached host list and translation of local edits into server calls.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Host, HostDiff, HostError, diff};

/// What `config.toml` stores: which server is "home" and the last list.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct HostCache {
    /// Endpoint of the main server; `None` = the local socket (default).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home: Option<String>,
    /// Last list received from the main server, for when it is offline.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hosts: Vec<Host>,
}

/// A call to send to the main server.
#[derive(Debug, Clone, PartialEq)]
pub enum HostOp {
    /// `hosts.put` with the full host, unknown fields included.
    Put(Host),
    /// `hosts.remove` for this host ID.
    Remove(String),
}

/// The cached list plus the rules to change it.
#[derive(Debug, Clone, Default)]
pub struct HostSync {
    cache: HostCache,
}

impl HostSync {
    /// Starts from the cache stored in the config.
    pub fn from_cache(cache: HostCache) -> Self {
        Self { cache }
    }

    /// The cache, to write back into the config.
    pub fn cache(&self) -> &HostCache {
        &self.cache
    }

    /// Current list (server's last answer, or the stored copy if offline).
    pub fn hosts(&self) -> &[Host] {
        &self.cache.hosts
    }

    /// Adopts a list from the server (`hosts.list` result) and says what changed.
    pub fn apply_remote(&mut self, remote: Vec<Host>) -> HostDiff {
        let changes = diff(&self.cache.hosts, &remote);
        self.cache.hosts = remote;
        changes
    }

    /// Adopts a `hosts_changed` payload: a host array, or `{"hosts": [...]}`.
    pub fn apply_changed(&mut self, payload: &Value) -> Result<HostDiff, HostError> {
        let list = payload.get("hosts").unwrap_or(payload);
        let hosts: Vec<Host> = serde_json::from_value(list.clone())?;
        Ok(self.apply_remote(hosts))
    }

    /// Calls needed to turn the cached list into `desired`.
    ///
    /// Puts come first (in `desired` order), then removes. Read-only hosts
    /// cannot be changed or removed.
    pub fn plan(&self, desired: &[Host]) -> Result<Vec<HostOp>, HostError> {
        let changes = diff(&self.cache.hosts, desired);
        let mut ops = Vec::new();
        for host in changes.added {
            ops.push(HostOp::Put(host));
        }
        for host in changes.changed {
            self.ensure_editable(&host.id)?;
            ops.push(HostOp::Put(host));
        }
        for host in changes.removed {
            self.ensure_editable(&host.id)?;
            ops.push(HostOp::Remove(host.id));
        }
        Ok(ops)
    }

    /// `put` for a new or edited host.
    pub fn put(&self, host: Host) -> Result<HostOp, HostError> {
        self.ensure_editable(&host.id)?;
        Ok(HostOp::Put(host))
    }

    /// `remove` for a cached host.
    pub fn remove(&self, id: &str) -> Result<HostOp, HostError> {
        self.find(id)?;
        self.ensure_editable(id)?;
        Ok(HostOp::Remove(id.to_owned()))
    }

    /// `put` of the cached host with a new name; every other field is kept.
    pub fn rename(&self, id: &str, name: &str) -> Result<HostOp, HostError> {
        let mut host = self.find(id)?.clone();
        self.ensure_editable(id)?;
        host.name = name.to_owned();
        Ok(HostOp::Put(host))
    }

    fn find(&self, id: &str) -> Result<&Host, HostError> {
        self.cache
            .hosts
            .iter()
            .find(|h| h.id == id)
            .ok_or_else(|| HostError::Unknown(id.to_owned()))
    }

    fn ensure_editable(&self, id: &str) -> Result<(), HostError> {
        match self.cache.hosts.iter().find(|h| h.id == id) {
            Some(h) if h.is_read_only() => Err(HostError::ReadOnly(id.to_owned())),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests;

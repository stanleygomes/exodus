//! Cached host list, its hash, and translation of local edits into calls.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::edit::{check_fields, check_list, validate};
use super::{
    Host, HostDiff, HostEdit, HostError, HostList, HostOp, HostsChanged, PutResult, RemoveResult,
    diff,
};

/// What `config.toml` stores: the last list and its hash. The main server
/// ("home") is the one the app connects to (`--endpoint`, by default the
/// local socket); it is not configurable in the file.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct HostCache {
    /// Last known list, for when the main server is offline.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hosts: Vec<Host>,
    /// Hash of `hosts` as the server reported it in `hosts.list`. `None` =
    /// unknown (never listed, or patched locally after a put/remove), so
    /// the next `hosts_changed` triggers a fresh `hosts.list`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
    /// Name shown for this machine (`this_machine_label`); empty = the
    /// hostname. Rex has no label for its own server, so it lives here.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub this_machine_label: String,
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

    /// Last list hash known to match [`HostSync::hosts`].
    pub fn hash(&self) -> Option<&str> {
        self.cache.hash.as_deref()
    }

    /// Adopts a `hosts.list` result (list and hash) and says what changed.
    pub fn apply_list(&mut self, list: HostList) -> HostDiff {
        let changes = diff(&self.cache.hosts, &list.hosts);
        self.cache.hosts = list.hosts;
        self.cache.hash = Some(list.hash);
        changes
    }

    /// Reads a `hosts_changed` payload; true = call `hosts.list` and
    /// [`HostSync::apply_list`]. False when the hash is the one cached.
    pub fn on_hosts_changed(&self, payload: &Value) -> Result<bool, HostError> {
        let event = HostsChanged::deserialize(payload)?;
        Ok(self.hash() != Some(event.hash.as_str()))
    }

    /// Patches the cache with the host a `hosts.put` stored.
    ///
    /// The returned hash may cover changes from other clients this cache
    /// has not seen, so it is not adopted: the hash becomes unknown and the
    /// `hosts_changed` that follows makes the app list again.
    pub fn apply_put(&mut self, result: PutResult) {
        let host = result.host;
        match self.cache.hosts.iter_mut().find(|h| h.id == host.id) {
            Some(slot) => *slot = host,
            None => self.cache.hosts.push(host),
        }
        self.cache.hash = None;
    }

    /// Patches the cache after `hosts.remove` (same hash rule as `apply_put`).
    pub fn apply_remove(&mut self, id: &str, result: &RemoveResult) {
        let before = self.cache.hosts.len();
        self.cache.hosts.retain(|h| h.id != id);
        if result.removed || self.cache.hosts.len() != before {
            self.cache.hash = None;
        }
    }

    /// Turns an edit into a call, checked against the cached list.
    ///
    /// Conflict handling: if the server answers `conflict`, list again,
    /// [`HostSync::apply_list`], and resolve the same edit once more. A
    /// rename then applies to the fresh host, and a label that is really
    /// taken fails here with [`HostError::LabelTaken`] instead of looping.
    pub fn resolve(&self, edit: &HostEdit) -> Result<HostOp, HostError> {
        match edit {
            HostEdit::Put(host) => self.put((**host).clone()),
            HostEdit::Rename { id, label } => self.rename(id, label),
            HostEdit::Remove(id) => self.remove(id),
        }
    }

    /// Calls needed to turn the cached list into `desired`.
    ///
    /// Puts come first (in `desired` order), then removes. Declared hosts
    /// (PLAN 7.4: read-only in the UI) cannot be changed or removed.
    pub fn plan(&self, desired: &[Host]) -> Result<Vec<HostOp>, HostError> {
        check_list(desired)?;
        let changes = diff(&self.cache.hosts, desired);
        let mut ops = Vec::new();
        for host in changes.added.into_iter().chain(changes.changed) {
            self.ensure_editable(&host.id)?;
            check_fields(&host)?;
            ops.push(HostOp::Put(Box::new(host)));
        }
        for host in changes.removed {
            self.ensure_editable(&host.id)?;
            ops.push(HostOp::Remove(host.id));
        }
        Ok(ops)
    }

    /// `hosts.put` for a new or edited host.
    pub fn put(&self, host: Host) -> Result<HostOp, HostError> {
        self.ensure_editable(&host.id)?;
        validate(&host, &self.cache.hosts)?;
        Ok(HostOp::Put(Box::new(host)))
    }

    /// `hosts.remove` for a cached host.
    pub fn remove(&self, id: &str) -> Result<HostOp, HostError> {
        self.find(id)?;
        self.ensure_editable(id)?;
        Ok(HostOp::Remove(id.to_owned()))
    }

    /// `hosts.put` of the cached host with a new `label`; all else is kept.
    pub fn rename(&self, id: &str, label: &str) -> Result<HostOp, HostError> {
        let mut host = self.find(id)?.clone();
        host.label = label.to_owned();
        self.put(host)
    }

    fn find(&self, id: &str) -> Result<&Host, HostError> {
        self.cache
            .hosts
            .iter()
            .find(|h| h.id == id)
            .ok_or_else(|| HostError::Unknown(id.to_owned()))
    }

    fn ensure_editable(&self, id: &str) -> Result<(), HostError> {
        match self
            .cache
            .hosts
            .iter()
            .find(|h| !id.is_empty() && h.id == id)
        {
            Some(h) if h.is_declared() => Err(HostError::ReadOnly(id.to_owned())),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod rex_tests;

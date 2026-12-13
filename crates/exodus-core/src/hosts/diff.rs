//! Difference between two host lists.

use std::collections::HashMap;

use super::Host;

/// What changed going from an old list to a new one.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HostDiff {
    /// Hosts only in the new list.
    pub added: Vec<Host>,
    /// Hosts only in the old list.
    pub removed: Vec<Host>,
    /// Hosts in both with different content (new version).
    pub changed: Vec<Host>,
}

impl HostDiff {
    /// True if the lists are equivalent.
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.changed.is_empty()
    }
}

/// Compares by `id`; order inside each group follows the input lists.
pub fn diff(old: &[Host], new: &[Host]) -> HostDiff {
    let old_by_id: HashMap<&str, &Host> = old.iter().map(|h| (h.id.as_str(), h)).collect();
    let new_ids: HashMap<&str, ()> = new.iter().map(|h| (h.id.as_str(), ())).collect();
    let mut out = HostDiff::default();
    for host in new {
        match old_by_id.get(host.id.as_str()) {
            None => out.added.push(host.clone()),
            Some(prev) if *prev != host => out.changed.push(host.clone()),
            Some(_) => {}
        }
    }
    out.removed = old
        .iter()
        .filter(|h| !new_ids.contains_key(h.id.as_str()))
        .cloned()
        .collect();
    out
}

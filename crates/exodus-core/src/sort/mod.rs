//! Sidebar order helpers. The sidebar always shows sessions and tabs in
//! the server's order; dragging moves one item (see [`move_item`]).

/// How much an item asks for the user, most urgent first.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum ActivityLevel {
    /// Blocked, error or finished and not seen.
    Attention,
    /// An agent is working.
    Working,
    /// Nothing going on.
    #[default]
    Idle,
}

/// Moves the item at `from` so that it ends at index `to` (drag and drop).
/// Returns false, leaving the list alone, when an index is out of range.
pub fn move_item<T>(list: &mut Vec<T>, from: usize, to: usize) -> bool {
    if from >= list.len() || to >= list.len() {
        return false;
    }
    let item = list.remove(from);
    list.insert(to, item);
    true
}

#[cfg(test)]
mod tests;

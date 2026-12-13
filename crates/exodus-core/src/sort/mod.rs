//! Ordering of sessions and tabs in the sidebar.
//!
//! Three modes, chosen separately for sessions and for tabs: Manual (the
//! stored order), Name (natural order: `tab2` before `tab10`, case
//! insensitive) and Activity (needs attention, then working, then the most
//! recent activity; ties keep the manual order). Everything here is pure:
//! items in, order out. Name and Activity are only views; the stored manual
//! order never changes unless the user drags (see [`move_item`] and
//! [`adopt_view_order`]).

use std::cmp::Ordering;

/// How a list is ordered.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SortMode {
    /// The stored order (drag to reorder).
    #[default]
    Manual,
    /// Natural, case-insensitive name order.
    Name,
    /// Needs attention first, then working, then latest activity.
    Activity,
}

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

/// What the sorter needs to know about one session or tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SortItem {
    /// Display name.
    pub name: String,
    /// Activity level.
    pub level: ActivityLevel,
    /// Unix ms of the last relevant activity; `None` when never.
    pub last_activity_ms: Option<i64>,
}

impl SortItem {
    /// Item with only a name (idle, no activity).
    pub fn named(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            level: ActivityLevel::Idle,
            last_activity_ms: None,
        }
    }
}

/// Indices of `items` (given in manual order) in display order.
pub fn order(mode: SortMode, items: &[SortItem]) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..items.len()).collect();
    match mode {
        SortMode::Manual => {}
        // `sort_by` is stable: equal items keep the manual order.
        SortMode::Name => idx.sort_by(|&a, &b| natural_cmp(&items[a].name, &items[b].name)),
        SortMode::Activity => idx.sort_by(|&a, &b| activity_cmp(&items[a], &items[b])),
    }
    idx
}

fn activity_cmp(a: &SortItem, b: &SortItem) -> Ordering {
    a.level
        .cmp(&b.level)
        .then_with(|| b.last_activity_ms.cmp(&a.last_activity_ms))
}

/// Natural order, ignoring case: digit runs compare as numbers.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let (na, nb) = (take_digits(&mut a), take_digits(&mut b));
                match cmp_numbers(&na, &nb) {
                    Ordering::Equal => {}
                    other => return other,
                }
            }
            (Some(x), Some(y)) => {
                a.next();
                b.next();
                match x.to_lowercase().cmp(y.to_lowercase()) {
                    Ordering::Equal => {}
                    other => return other,
                }
            }
        }
    }
}

fn take_digits(it: &mut std::iter::Peekable<std::str::Chars<'_>>) -> String {
    let mut s = String::new();
    while let Some(c) = it.next_if(char::is_ascii_digit) {
        s.push(c);
    }
    s
}

/// Compares digit strings as numbers without overflowing.
fn cmp_numbers(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.trim_start_matches('0'), b.trim_start_matches('0'));
    a.len().cmp(&b.len()).then_with(|| a.cmp(b))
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

/// Applies a display order (from [`order`]) to the list: dragging while
/// Name or Activity is active makes the order on screen the new manual one.
pub fn adopt_view_order<T: Clone>(items: &[T], view: &[usize]) -> Vec<T> {
    view.iter().filter_map(|&i| items.get(i).cloned()).collect()
}

/// Merges a stored manual order with the ids that exist now: known ids keep
/// their stored position, ids that vanished are dropped and new ones go to
/// the end in the order given.
pub fn reconcile_manual(stored: &[String], current: &[String]) -> Vec<String> {
    let mut out: Vec<String> = stored
        .iter()
        .filter(|id| current.contains(id))
        .cloned()
        .collect();
    for id in current {
        if !out.contains(id) {
            out.push(id.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests;

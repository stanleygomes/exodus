//! Global search (Ctrl+K): tabs, sessions, notes, commands and settings in
//! one index.
//!
//! In-memory and rebuilt by the app whenever the data changes. A query is
//! split into words; every word must match some field of an item. Per word
//! and field, the best match wins: prefix of a word (best) > inside a word >
//! subsequence ("fuzzy"; never in note content). Titles and names weigh more
//! than folders, hosts or content, and tabs with an agent or needing
//! attention get a small bonus. Results come grouped (tabs and sessions /
//! notes) with the byte ranges that matched, for highlighting.
//!
//! Speed: a per-field character mask rejects most fields without scanning;
//! ranges are computed only for the returned hits.

mod item;
mod matcher;

pub use item::{Field, FieldKind, Item, ItemKind, TabInfo};

use std::ops::Range;

/// The ranges that matched inside one field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldMatch {
    /// Which field.
    pub field: FieldKind,
    /// Sorted, non-overlapping byte ranges into the field text.
    pub ranges: Vec<Range<usize>>,
}

/// One search result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    /// ID of the item, as given when indexing.
    pub id: String,
    /// What it is.
    pub kind: ItemKind,
    /// Higher is better.
    pub score: u32,
    /// Where it matched, for highlighting.
    pub matches: Vec<FieldMatch>,
}

/// Results of a query, grouped like the search popup.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Results {
    /// "Abas e sessões" group, best first.
    pub tabs_and_sessions: Vec<Hit>,
    /// "Notas" group, best first.
    pub notes: Vec<Hit>,
    /// "Comandos" group, best first.
    pub commands: Vec<Hit>,
    /// "Configurações" group, best first.
    pub settings: Vec<Hit>,
}

/// The searchable items.
#[derive(Debug, Clone, Default)]
pub struct Index {
    items: Vec<Item>,
}

impl Index {
    /// Builds an index from items.
    pub fn new(items: Vec<Item>) -> Self {
        Self { items }
    }

    /// Number of items.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// True if there are no items.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Replaces every item of `kind` (for example all notes after a reload).
    pub fn replace_kind(&mut self, kind: ItemKind, items: Vec<Item>) {
        self.items.retain(|i| i.kind() != kind);
        self.items.extend(items);
    }

    /// Runs a query, keeping at most `limit` hits per group.
    ///
    /// An empty query returns the first items of each group in index order.
    pub fn search(&self, query: &str, limit: usize) -> Results {
        let terms = matcher::terms(query);
        let mut scored: Vec<(u32, usize)> = Vec::new();
        for (pos, item) in self.items.iter().enumerate() {
            if let Some(score) = matcher::score_item(item, &terms) {
                scored.push((score, pos));
            }
        }
        scored.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        let mut out = Results::default();
        for (score, pos) in scored {
            let item = &self.items[pos];
            let group = match item.kind() {
                ItemKind::Note => &mut out.notes,
                ItemKind::Command => &mut out.commands,
                ItemKind::Setting => &mut out.settings,
                ItemKind::Tab | ItemKind::Session => &mut out.tabs_and_sessions,
            };
            if group.len() < limit {
                group.push(Hit {
                    id: item.id().to_owned(),
                    kind: item.kind(),
                    score,
                    matches: matcher::matches(item, &terms),
                });
            }
        }
        out
    }
}

#[cfg(test)]
mod tests;

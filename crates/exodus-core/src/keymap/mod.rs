//! Keybindings: stable actions, a toolkit-independent key type, the default
//! map, the effective map (defaults + `[keybindings]`) and the generated
//! reference file, and the import from VS Code ([`import`]).
//!
//! Rules for the effective map:
//! - the file only lists differences; `none` frees a default key;
//! - a custom entry on a default key replaces it;
//! - two entries that normalize to the same key (for example `Ctrl+Shift+T`
//!   and `ctrl+shift+t`) are a conflict: both are ignored, the default (if
//!   any) stays, and an [`Issue::Conflict`] is reported;
//! - invalid keys and unknown actions are ignored and reported.

mod action;
mod defaults;
mod editor;
pub mod import;
mod key;
pub mod rebind;
mod reference;

use std::collections::BTreeMap;

pub use action::Action;
pub use defaults::default_bindings;
pub use editor::EditorAction;
pub use key::{Key, KeyCode, KeyError, Modifiers, Named};
pub use reference::{reference_text, write_reference};

/// One entry of the effective map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    /// The chord.
    pub key: Key,
    /// What it does ([`Action::None`] when disabled).
    pub action: Action,
    /// The default action of this key, if it has one.
    pub default: Option<Action>,
    /// Differs from the default (changed, disabled or added by the user).
    pub customized: bool,
}

impl Binding {
    /// The TOML line to paste in `[keybindings]`: `"ctrl+shift+t" = "tab.new"`.
    pub fn to_toml(&self) -> String {
        format!("\"{}\" = \"{}\"", self.key, self.action)
    }
}

/// A problem with the user's entries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Issue {
    /// The key text does not parse.
    InvalidKey {
        /// As written in the file.
        key: String,
        /// Why.
        error: KeyError,
    },
    /// The action name is unknown.
    UnknownAction {
        /// As written in the file.
        key: String,
        /// The unknown name.
        action: String,
    },
    /// Several entries for the same key.
    Conflict {
        /// Normalized key.
        key: Key,
        /// The competing actions, ordered by the key as written.
        actions: Vec<Action>,
    },
}

/// The effective map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keymap {
    bindings: Vec<Binding>,
    issues: Vec<Issue>,
}

impl Keymap {
    /// Only the defaults.
    pub fn defaults() -> Self {
        Self::from_overrides(&BTreeMap::new())
    }

    /// Defaults plus the raw `[keybindings]` table of the config.
    pub fn from_overrides(raw: &BTreeMap<String, String>) -> Self {
        let defaults = default_bindings();
        let (entries, mut issues) = parse_entries(raw);
        let mut by_key: BTreeMap<String, Vec<Action>> = BTreeMap::new();
        for (key, action) in &entries {
            by_key.entry(key.to_string()).or_default().push(*action);
        }
        let mut bindings: Vec<Binding> = defaults
            .iter()
            .map(|(key, action)| Binding {
                key: *key,
                action: *action,
                default: Some(*action),
                customized: false,
            })
            .collect();
        for (key, actions) in by_key {
            let Some(parsed) = entries
                .iter()
                .find(|(k, _)| k.to_string() == key)
                .map(|(k, _)| *k)
            else {
                continue;
            };
            if actions.len() > 1 {
                issues.push(Issue::Conflict {
                    key: parsed,
                    actions,
                });
            } else {
                apply(&mut bindings, parsed, actions[0]);
            }
        }
        Self { bindings, issues }
    }

    /// Every entry, in action order (default entries first).
    pub fn bindings(&self) -> &[Binding] {
        &self.bindings
    }

    /// Problems found in the user's entries.
    pub fn issues(&self) -> &[Issue] {
        &self.issues
    }

    /// The action bound to `key`; `None` when free or disabled.
    pub fn lookup(&self, key: &Key) -> Option<Action> {
        let binding = self.bindings.iter().find(|b| b.key == *key)?;
        (binding.action != Action::None).then_some(binding.action)
    }

    /// The keys bound to `action`.
    pub fn keys_for(&self, action: Action) -> Vec<Key> {
        self.bindings
            .iter()
            .filter(|b| b.action == action)
            .map(|b| b.key)
            .collect()
    }
}

/// Parse the raw table; invalid entries become issues. Order follows the raw
/// map (alphabetical by the written key).
fn parse_entries(raw: &BTreeMap<String, String>) -> (Vec<(Key, Action)>, Vec<Issue>) {
    let (mut entries, mut issues) = (Vec::new(), Vec::new());
    for (text, name) in raw {
        match (Key::parse(text), Action::parse(name)) {
            (Ok(key), Some(action)) => entries.push((key, action)),
            (Err(error), _) => issues.push(Issue::InvalidKey {
                key: text.clone(),
                error,
            }),
            (Ok(_), None) => {
                issues.push(Issue::UnknownAction {
                    key: text.clone(),
                    action: name.clone(),
                });
            }
        }
    }
    (entries, issues)
}

fn apply(bindings: &mut Vec<Binding>, key: Key, action: Action) {
    match bindings.iter_mut().find(|b| b.key == key) {
        Some(existing) => {
            existing.action = action;
            existing.customized = existing.default != Some(action);
        }
        None => bindings.push(Binding {
            key,
            action,
            default: None,
            customized: true,
        }),
    }
}

#[cfg(test)]
mod tests;

//! Import shortcuts from VS Code's `keybindings.json` (PLAN §7.5.1).
//!
//! - [`find_sources`] lists the `keybindings.json` of VS Code, Code - OSS,
//!   VSCodium and Cursor that exist under the XDG config folder.
//! - [`plan`] reads one (JSONC: comments and trailing commas) and splits it
//!   against the effective [`Keymap`]: entries that go in, entries that
//!   conflict with a current binding (the user keeps or replaces each) and
//!   skipped entries with the reason (key sequences, `when` without an
//!   equivalent, commands without a pair, removals without a pair...).
//! - `when` becomes the [`Context`]: `editorTextFocus` = the file editor,
//!   none = global, `terminalFocus` = the terminal (global actions act
//!   there too). Editor actions only fit the editor; global ones never fit
//!   an editor-only `when`.
//! - A removal (`-command`) turns the matching current binding into `none`.
//! - [`Entry::guarded`]: a global action on plain Ctrl+C/D/K/L/R/Z would
//!   take that key from the terminal; the app keeps it unchecked until
//!   the user confirms.
//! - [`apply_import`] merges the chosen entries into the raw
//!   `[keybindings]` table (only differences from the defaults); the app
//!   saves it through the normal config path.
//! - [`ensure_keybindings_section`] creates an empty `[keybindings]` with a
//!   pointer to the reference file, for "Edit shortcuts".

mod apply;
mod commands;
mod jsonc;
mod keys;
mod resolve;
mod sources;
mod when;

use std::path::PathBuf;

pub use apply::{apply_import, ensure_keybindings_section, keybindings_line};
pub use sources::{Source, VsCodeEditor, find_sources};
pub use when::Context;

use super::{Action, Key, KeyCode, Keymap};

/// Failure reading a `keybindings.json` (bad entries are skipped instead).
#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    /// The file could not be read.
    #[error("{path}: {source}")]
    Io {
        /// The file.
        path: PathBuf,
        /// Cause.
        source: std::io::Error,
    },
    /// Not JSONC; the parser's detail.
    #[error("not a keybindings.json: {0}")]
    Format(String),
    /// Valid JSONC, but not a list of bindings.
    #[error("not a keybindings.json: expected a list of bindings")]
    NotAList,
}

/// Why a VS Code binding was not imported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkipReason {
    /// A key sequence (`ctrl+k ctrl+c`).
    Chord,
    /// The key does not convert (the text says why).
    InvalidKey(String),
    /// A `when` clause without an Exodus equivalent.
    UnsupportedWhen(String),
    /// A command without an Exodus action.
    UnknownCommand,
    /// A command with `args` (Exodus actions take none).
    HasArgs,
    /// The action does not act in that context (an editor command on the
    /// terminal, a global one only inside the editor).
    WrongContext(Context),
    /// A `-command` that removes nothing Exodus has.
    RemovalWithoutPair,
    /// The file binds the key to several Exodus actions (Exodus has one
    /// action per key).
    SameKey(Vec<Action>),
    /// The key already does that.
    AlreadyBound,
    /// Not an object with `key` and `command`.
    Malformed,
}

/// A binding that was not imported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    /// The key as written in the file.
    pub key: String,
    /// The command as written (with the `-` of a removal).
    pub command: String,
    /// Why.
    pub reason: SkipReason,
}

/// A binding that can be imported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The chord.
    pub key: Key,
    /// What it will do ([`Action::None`] for a removal).
    pub action: Action,
    /// The VS Code command (with the `-` of a removal).
    pub command: String,
    /// Where it acted in VS Code.
    pub context: Context,
    /// What the key does now in Exodus (`None` = free).
    pub current: Option<Action>,
    /// Takes plain Ctrl+C/D/K/L/R/Z from the terminal: needs an explicit
    /// confirmation and starts unchecked.
    pub guarded: bool,
}

impl Entry {
    /// The line it becomes in `[keybindings]`.
    pub fn to_toml(&self) -> String {
        format!("\"{}\" = \"{}\"", self.key, self.action)
    }
}

/// The preview of an import.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ImportPlan {
    /// Free keys (and removals of current bindings): they go in.
    pub ready: Vec<Entry>,
    /// Keys bound to another action now: keep or replace.
    pub conflicts: Vec<Entry>,
    /// What was left out, in file order.
    pub skipped: Vec<Skipped>,
}

/// Terminal control keys that a global shortcut must not take silently.
const TERMINAL_KEYS: [char; 6] = ['c', 'd', 'k', 'l', 'r', 'z'];

/// Whether binding `action` on `key` takes a terminal control key.
pub fn takes_terminal_key(key: &Key, action: Action) -> bool {
    let m = key.modifiers;
    let plain_ctrl = m.ctrl && !m.alt && !m.shift && !m.super_key;
    let control_key = matches!(key.code, KeyCode::Char(c) if TERMINAL_KEYS.contains(&c));
    plain_ctrl && control_key && action != Action::None && !action.is_editor()
}

/// Read `source` and plan its import against `keymap`.
pub fn read_plan(source: &Source, keymap: &Keymap) -> Result<ImportPlan, ImportError> {
    let text = std::fs::read_to_string(&source.path).map_err(|e| ImportError::Io {
        path: source.path.clone(),
        source: e,
    })?;
    plan(&text, keymap)
}

/// Plan the import of the text of a `keybindings.json` against `keymap`.
pub fn plan(text: &str, keymap: &Keymap) -> Result<ImportPlan, ImportError> {
    let value: serde_json::Value = serde_json::from_str(&jsonc::to_json(text))
        .map_err(|e| ImportError::Format(e.to_string()))?;
    let Some(items) = value.as_array() else {
        return Err(ImportError::NotAList);
    };
    Ok(resolve::resolve(items, keymap))
}

#[cfg(test)]
mod tests;

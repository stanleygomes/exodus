//! `config.toml`: typed model, tolerant reading, minimal writing and live
//! reload.
//!
//! - Defaults live in code ([`model`]); the file only holds what differs.
//! - Reading never fails on content: unknown fields are kept and reported,
//!   invalid values fall back to the default with a [`Warning`].
//! - Writing edits the existing document with `toml_edit`, so comments, order
//!   and unknown fields written by hand survive.
//! - [`ConfigWatcher`] reloads on external edits (event driven, no polling) and
//!   reports which [`Section`]s changed.
//! - `[keybindings]` is kept as a raw table; the `keymap` module interprets it.

mod fields;
mod hosts;
mod model;
mod paths;
mod sections;
mod warning;
mod watch;
mod write;

use std::collections::BTreeMap;
use std::path::PathBuf;

use toml_edit::{DocumentMut, Item};

pub use fields::Choice;
pub use model::{
    Appearance, CloseLastTab, Config, CursorStyle, GlassMode, InhibitSuspend, Notifications, Panel,
    PanelTab, Power, Sessions, SortMode, Tabs, Terminal, ThemeMode,
};
pub use paths::Paths;
pub use warning::{Warning, WarningKind};
pub use watch::{ConfigChange, ConfigWatcher};
pub(crate) use write::write_atomic;

use fields::Reader;
use sections::FileSection;

/// Top-level sections of the file, used to diff two configs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    /// `[appearance]`.
    Appearance,
    /// `[terminal]`.
    Terminal,
    /// `[tabs]`.
    Tabs,
    /// `[power]`.
    Power,
    /// `[notifications]`.
    Notifications,
    /// `[hosts]`.
    Hosts,
    /// `[sessions]`.
    Sessions,
    /// `[panel]`.
    Panel,
    /// `[keybindings]`.
    Keybindings,
}

impl Section {
    /// Every section, in file order.
    pub const ALL: [Self; 9] = [
        Self::Appearance,
        Self::Terminal,
        Self::Tabs,
        Self::Power,
        Self::Notifications,
        Self::Hosts,
        Self::Sessions,
        Self::Panel,
        Self::Keybindings,
    ];
}

/// Errors of the config module (content problems are [`Warning`]s instead).
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// No usable `HOME` and no absolute `XDG_*_HOME`.
    #[error("pasta pessoal não encontrada")]
    NoHome,
    /// Reading or writing a file failed.
    #[error("{path}: {source}")]
    Io {
        /// File involved.
        path: PathBuf,
        /// Cause.
        source: std::io::Error,
    },
    /// The file is not valid TOML (it is never overwritten in that state).
    #[error("TOML inválido: {0}")]
    Syntax(String),
    /// The file watcher could not start.
    #[error("vigia do arquivo: {0}")]
    Watch(#[from] notify::Error),
}

/// A parsed config plus what was wrong with it.
#[derive(Debug, Clone, PartialEq)]
pub struct Loaded {
    /// The effective config.
    pub config: Config,
    /// Problems found, in file order.
    pub warnings: Vec<Warning>,
}

const KNOWN: [&str; 9] = [
    "appearance",
    "terminal",
    "tabs",
    "power",
    "notifications",
    "hosts",
    "sessions",
    "panel",
    "keybindings",
];

impl Config {
    /// Parse the text of a `config.toml`.
    pub fn parse(text: &str) -> Result<Loaded, ConfigError> {
        let doc: DocumentMut = text
            .parse()
            .map_err(|e: toml_edit::TomlError| ConfigError::Syntax(e.to_string()))?;
        let mut warnings = Vec::new();
        let config = Self {
            appearance: read_section(&doc, &mut warnings),
            terminal: read_section(&doc, &mut warnings),
            tabs: read_section(&doc, &mut warnings),
            power: read_section(&doc, &mut warnings),
            notifications: read_section(&doc, &mut warnings),
            hosts: read_section(&doc, &mut warnings),
            sessions: read_section(&doc, &mut warnings),
            panel: read_section(&doc, &mut warnings),
            keybindings: read_keybindings(&doc, &mut warnings),
        };
        for (key, _) in doc.iter().filter(|(k, _)| !KNOWN.contains(k)) {
            warnings.push(Warning::unknown(key.to_owned()));
        }
        Ok(Loaded { config, warnings })
    }

    /// Load from disk. A missing file is all defaults; an unreadable TOML
    /// syntax is all defaults plus a [`WarningKind::Syntax`] warning.
    pub fn load(paths: &Paths) -> Result<Loaded, ConfigError> {
        let path = paths.config_file();
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(source) => return Err(ConfigError::Io { path, source }),
        };
        Ok(Self::parse(&text).unwrap_or_else(|e| Loaded {
            config: Self::default(),
            warnings: vec![Warning {
                path: String::new(),
                kind: WarningKind::Syntax(e.to_string()),
            }],
        }))
    }

    /// Sections whose content differs between `self` and `other`.
    pub fn changed_sections(&self, other: &Self) -> Vec<Section> {
        let checks = [
            (Section::Appearance, self.appearance == other.appearance),
            (Section::Terminal, self.terminal == other.terminal),
            (Section::Tabs, self.tabs == other.tabs),
            (Section::Power, self.power == other.power),
            (
                Section::Notifications,
                self.notifications == other.notifications,
            ),
            (Section::Hosts, self.hosts == other.hosts),
            (Section::Sessions, self.sessions == other.sessions),
            (Section::Panel, self.panel == other.panel),
            (Section::Keybindings, self.keybindings == other.keybindings),
        ];
        checks
            .into_iter()
            .filter(|(_, same)| !same)
            .map(|(s, _)| s)
            .collect()
    }
}

fn read_section<S: FileSection>(doc: &DocumentMut, warnings: &mut Vec<Warning>) -> S {
    let item = doc.get(S::NAME);
    if item.is_some_and(|i| !i.is_table_like()) {
        warnings.push(Warning::invalid(S::NAME.to_owned(), "esperava uma tabela"));
        return S::default();
    }
    let mut reader = Reader::new(item.and_then(Item::as_table_like), S::NAME, warnings);
    let section = S::read(&mut reader);
    reader.finish();
    section
}

fn read_keybindings(doc: &DocumentMut, warnings: &mut Vec<Warning>) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let Some(item) = doc.get("keybindings") else {
        return map;
    };
    let Some(table) = item.as_table_like() else {
        warnings.push(Warning::invalid(
            "keybindings".into(),
            "esperava uma tabela",
        ));
        return map;
    };
    for (key, value) in table.iter() {
        match value.as_str() {
            Some(action) => {
                map.insert(key.to_owned(), action.to_owned());
            }
            None => warnings.push(Warning::invalid(
                format!("keybindings.{key}"),
                "esperava o nome de uma ação (texto); linha ignorada",
            )),
        }
    }
    map
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_write;

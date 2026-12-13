//! Writing the config: only what differs from the default, editing the
//! existing document so comments, order and unknown fields survive.

use std::path::Path;

use toml_edit::{DocumentMut, Item, Table, Value};

use super::fields::Writer;
use super::sections::FileSection;
use super::{Config, ConfigError, Paths, Section};

impl Config {
    /// Produce the new file text from the current one (`existing` may be
    /// empty). Fails on invalid TOML so a hand-broken file is never clobbered.
    pub fn render(&self, existing: &str) -> Result<String, ConfigError> {
        let mut doc: DocumentMut = existing
            .parse()
            .map_err(|e: toml_edit::TomlError| ConfigError::Syntax(e.to_string()))?;
        for section in Section::ALL {
            self.write_one(&mut doc, section);
        }
        Ok(doc.to_string())
    }

    /// Like [`Config::render`], but only `section` comes from `self`: the
    /// rest of `existing` stays as it is, including hand edits made after
    /// this config was loaded.
    pub fn render_section(&self, existing: &str, section: Section) -> Result<String, ConfigError> {
        let mut doc: DocumentMut = existing
            .parse()
            .map_err(|e: toml_edit::TomlError| ConfigError::Syntax(e.to_string()))?;
        self.write_one(&mut doc, section);
        Ok(doc.to_string())
    }

    /// Save only `section`, re-reading the file first (atomic, like
    /// [`Config::save`]).
    pub fn save_section(&self, paths: &Paths, section: Section) -> Result<String, ConfigError> {
        let path = paths.config_file();
        let existing = read_or_empty(&path)?;
        let text = self.render_section(&existing, section)?;
        if text != existing {
            write_atomic(&path, &text)?;
        }
        Ok(text)
    }

    fn write_one(&self, doc: &mut DocumentMut, section: Section) {
        match section {
            Section::Appearance => write_section(doc, &self.appearance),
            Section::Terminal => write_section(doc, &self.terminal),
            Section::Tabs => write_section(doc, &self.tabs),
            Section::Power => write_section(doc, &self.power),
            Section::Notifications => write_section(doc, &self.notifications),
            Section::Hosts => write_section(doc, &self.hosts),
            Section::Sessions => write_section(doc, &self.sessions),
            Section::Panel => write_section(doc, &self.panel),
            Section::Keybindings => write_keybindings(doc, self),
        }
    }

    /// Save to `config.toml`, atomically (temp file + rename).
    pub fn save(&self, paths: &Paths) -> Result<String, ConfigError> {
        let path = paths.config_file();
        let existing = read_or_empty(&path)?;
        let text = self.render(&existing)?;
        if text != existing {
            write_atomic(&path, &text)?;
        }
        Ok(text)
    }
}

pub(super) fn read_or_empty(path: &Path) -> Result<String, ConfigError> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(source) => Err(ConfigError::Io {
            path: path.to_owned(),
            source,
        }),
    }
}

/// Write `text` to `path` through a sibling temp file and a rename.
pub(crate) fn write_atomic(path: &Path, text: &str) -> Result<(), ConfigError> {
    let io = |source| ConfigError::Io {
        path: path.to_owned(),
        source,
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(io)?;
    }
    let tmp = path.with_extension("toml.tmp");
    std::fs::write(&tmp, text).map_err(io)?;
    std::fs::rename(&tmp, path).map_err(io)
}

/// Get the table `name`, creating it when absent or not a table. The flag
/// tells whether it was created now.
fn table_for<'a>(doc: &'a mut DocumentMut, name: &str) -> (&'a mut Item, bool) {
    let root = doc.as_table_mut();
    let created = !root.get(name).is_some_and(Item::is_table_like);
    if created {
        root.insert(name, Item::Table(Table::new()));
    }
    (root.entry(name).or_insert(Item::None), created)
}

fn write_section<S: FileSection>(doc: &mut DocumentMut, section: &S) {
    let (item, created) = table_for(doc, S::NAME);
    let Some(table) = item.as_table_like_mut() else {
        return;
    };
    section.write(&mut Writer::new(table));
    if created && table.is_empty() {
        doc.as_table_mut().remove(S::NAME);
    }
}

fn write_keybindings(doc: &mut DocumentMut, config: &Config) {
    let (item, created) = table_for(doc, "keybindings");
    let Some(table) = item.as_table_like_mut() else {
        return;
    };
    let stale: Vec<String> = table
        .iter()
        .map(|(k, _)| k.to_owned())
        .filter(|k| !config.keybindings.contains_key(k))
        .collect();
    for key in stale {
        table.remove(&key);
    }
    let mut writer = Writer::new(table);
    for (key, action) in &config.keybindings {
        writer.put(key, Value::from(action.as_str()), false);
    }
    if created && table.is_empty() {
        doc.as_table_mut().remove("keybindings");
    }
}

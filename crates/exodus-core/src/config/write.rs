//! Writing the config: only what differs from the default, editing the
//! existing document so comments, order and unknown fields survive.

use std::path::{Path, PathBuf};

use toml_edit::{DocumentMut, Item, Table, TableLike, Value};

use super::fields::{Reader, Writer};
use super::sections::FileSection;
use super::{Config, ConfigError, Paths, Section, WarningKind};

impl Config {
    /// Produce the new file text from the current one (`existing` may be
    /// empty), writing only `sections` from `self`: the rest of `existing`
    /// stays as it is, including hand edits made after this config was
    /// loaded. In the sections written, a key whose value in `existing` is
    /// invalid (a warning on load) keeps its raw text unless `self` changed
    /// that field. Fails on invalid TOML so a hand-broken file is never
    /// clobbered.
    pub fn render_sections(
        &self,
        existing: &str,
        sections: &[Section],
    ) -> Result<String, ConfigError> {
        let mut doc: DocumentMut = existing
            .parse()
            .map_err(|e: toml_edit::TomlError| ConfigError::Syntax(e.to_string()))?;
        for section in sections {
            self.write_one(&mut doc, *section);
        }
        Ok(doc.to_string())
    }

    /// Save only `sections` to `config.toml`, re-reading the file from
    /// disk first; atomic (temp file + rename). Returns the new text.
    pub fn save_sections(
        &self,
        paths: &Paths,
        sections: &[Section],
    ) -> Result<String, ConfigError> {
        let path = paths.config_file();
        let existing = read_or_empty(&path)?;
        let text = self.render_sections(&existing, sections)?;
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
            Section::Panel => write_section(doc, &self.panel),
            Section::Editor => write_section(doc, &self.editor),
            Section::Moses => write_section(doc, &self.moses),
            Section::Keybindings => write_keybindings(doc, self),
        }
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

/// Write `text` to `path` through a temp file and a rename. A symlink is
/// kept: the text goes to the file it points to (temp file and rename in
/// the target's folder).
pub(crate) fn write_atomic(path: &Path, text: &str) -> Result<(), ConfigError> {
    let io = |source| ConfigError::Io {
        path: path.to_owned(),
        source,
    };
    let target = resolve_link(path).map_err(io)?;
    if let Some(dir) = target.parent() {
        std::fs::create_dir_all(dir).map_err(io)?;
    }
    let mut name = target.file_name().unwrap_or_default().to_owned();
    name.push(".tmp");
    let tmp = target.with_file_name(name);
    std::fs::write(&tmp, text).map_err(io)?;
    std::fs::rename(&tmp, &target).map_err(io)
}

/// The file `path` ends up at, following symlinks (also dangling ones and
/// chains, up to a limit); `path` itself when it is not a link.
pub(super) fn resolve_link(path: &Path) -> std::io::Result<PathBuf> {
    let mut current = path.to_owned();
    for _ in 0..MAX_LINKS {
        match std::fs::symlink_metadata(&current) {
            Ok(meta) if meta.file_type().is_symlink() => {
                let next = std::fs::read_link(&current)?;
                current = match current.parent() {
                    Some(dir) if next.is_relative() => dir.join(next),
                    _ => next,
                };
            }
            Ok(_) => return Ok(current),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(current),
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::other("too many levels of symbolic links"))
}

/// Symlinks followed before giving up (a loop).
const MAX_LINKS: usize = 40;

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
    let keep = invalid_kept(&*table, section);
    section.write(&mut Writer::keeping(table, keep));
    if created && table.is_empty() {
        doc.as_table_mut().remove(S::NAME);
    }
}

/// Keys of `table` whose value is invalid (a warning on load) and that
/// `section` leaves as loaded: writing them would turn what the user wrote
/// by hand into the default.
fn invalid_kept<S: FileSection>(table: &dyn TableLike, section: &S) -> Vec<String> {
    let mut warnings = Vec::new();
    let loaded = {
        let mut reader = Reader::new(Some(table), S::NAME, &mut warnings);
        S::read(&mut reader)
    };
    let prefix = format!("{}.", S::NAME);
    let (as_loaded, as_now) = (rendered(&loaded), rendered(section));
    let text = |t: &Table, key: &str| t.get(key).map(Item::to_string);
    warnings
        .iter()
        .filter(|w| matches!(w.kind, WarningKind::InvalidValue(_)))
        .filter_map(|w| w.path.strip_prefix(&prefix))
        .filter(|key| text(&as_loaded, key) == text(&as_now, key))
        .map(str::to_owned)
        .collect()
}

/// What `section` writes on an empty table.
fn rendered<S: FileSection>(section: &S) -> Table {
    let mut table = Table::new();
    section.write(&mut Writer::new(&mut table));
    table
}

fn write_keybindings(doc: &mut DocumentMut, config: &Config) {
    let (item, created) = table_for(doc, "keybindings");
    let Some(table) = item.as_table_like_mut() else {
        return;
    };
    // Entries that are not a string were ignored on load (with a warning):
    // they stay as the user wrote them.
    let stale: Vec<String> = table
        .iter()
        .filter(|(_, v)| v.as_str().is_some())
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

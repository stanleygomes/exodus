//! Writing an import into `[keybindings]` and preparing the section for
//! "Edit shortcuts".

use std::collections::BTreeMap;

use toml_edit::DocumentMut;

use super::Entry;
use crate::config::{ConfigError, Paths, write_atomic};
use crate::keymap::{Action, Key, default_bindings};

/// The raw `[keybindings]` table with `chosen` merged in. Entries already
/// in `raw` for the same key (in any spelling) are replaced; an entry equal
/// to the default of its key only removes the override (the file keeps
/// differences only).
pub fn apply_import(raw: &BTreeMap<String, String>, chosen: &[&Entry]) -> BTreeMap<String, String> {
    let defaults = default_bindings();
    let mut out = raw.clone();
    for entry in chosen {
        out.retain(|text, _| Key::parse(text).ok() != Some(entry.key));
        let default = defaults
            .iter()
            .find(|(k, _)| *k == entry.key)
            .map_or(Action::None, |(_, a)| *a);
        if entry.action != default {
            out.insert(entry.key.to_string(), entry.action.name());
        }
    }
    out
}

const SECTION: &str = "\
[keybindings]
# Only what differs from the defaults. Every action and default key:
# keybindings.reference.toml (same folder). \"none\" frees a key, e.g.
# \"alt+1\" = \"none\"
";

/// The 1-based line of the `[keybindings]` header in `text`.
pub fn keybindings_line(text: &str) -> Option<u32> {
    let index = text.lines().position(|l| {
        let l = l.trim_start();
        l.starts_with("[keybindings]") || l.starts_with("keybindings")
    })?;
    u32::try_from(index + 1).ok()
}

/// Make sure `config.toml` has a `[keybindings]` section (appended, with a
/// comment pointing to the reference file, when missing; the rest of the
/// file is untouched) and return the line of its header. Fails on invalid
/// TOML without touching the file.
pub fn ensure_keybindings_section(paths: &Paths) -> Result<u32, ConfigError> {
    let path = paths.config_file();
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(source) => return Err(ConfigError::Io { path, source }),
    };
    let doc: DocumentMut = text
        .parse()
        .map_err(|e: toml_edit::TomlError| ConfigError::Syntax(e.to_string()))?;
    if doc.get("keybindings").is_some() {
        return Ok(keybindings_line(&text).unwrap_or(1));
    }
    let mut next = text.clone();
    if !next.is_empty() {
        if !next.ends_with('\n') {
            next.push('\n');
        }
        next.push('\n');
    }
    next.push_str(SECTION);
    write_atomic(&path, &next)?;
    Ok(keybindings_line(&next).unwrap_or(1))
}

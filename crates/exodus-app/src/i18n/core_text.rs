//! Texts for what `exodus-core` reports. The core has no UI and no notion
//! of language: its warnings and errors are typed (their `Display` is plain
//! English, for logs), and these functions put them in the UI language.

use exodus_core::config::{ConfigError, Invalid, Warning, WarningKind};
use exodus_core::format::{ErrorKind, FormatError};
use exodus_core::keymap::import::ImportError;
use exodus_core::notes::NoteError;

/// A `config.toml` warning: `appearance.mode: expected one of …`.
#[must_use]
pub fn warning(w: &Warning) -> String {
    match &w.kind {
        WarningKind::Syntax(e) => t!("error.config.syntax", detail = e),
        WarningKind::UnknownField => t!("error.config.unknown_field", path = w.path),
        WarningKind::InvalidValue(r) => {
            t!("error.config.invalid", path = w.path, reason = invalid(r))
        }
    }
}

/// Why a value was rejected.
fn invalid(r: &Invalid) -> String {
    match r {
        Invalid::ExpectedTable => t!("error.config.expected_table").to_owned(),
        Invalid::ExpectedValue => t!("error.config.expected_value").to_owned(),
        Invalid::ExpectedText => t!("error.config.expected_text").to_owned(),
        Invalid::ExpectedBool => t!("error.config.expected_bool").to_owned(),
        Invalid::ExpectedNumber => t!("error.config.expected_number").to_owned(),
        Invalid::ExpectedInteger => t!("error.config.expected_integer").to_owned(),
        Invalid::OutOfRange { lo, hi } => t!("error.config.out_of_range", lo = lo, hi = hi),
        Invalid::ExpectedOneOf(all) => t!("error.config.one_of", choices = all.join(", ")),
        Invalid::ExpectedActionName => t!("error.config.action_name").to_owned(),
        Invalid::ExpectedTableList => t!("error.config.table_list").to_owned(),
        Invalid::HostsSkipped => t!("error.config.hosts_skipped").to_owned(),
        Invalid::PrimaryRemoved => t!("error.config.primary_removed").to_owned(),
    }
}

/// A failure saving or reading `config.toml`.
#[must_use]
pub fn config_error(e: &ConfigError) -> String {
    match e {
        ConfigError::NoHome => t!("error.config.no_home").to_owned(),
        ConfigError::Io { path, source } => {
            t!("error.io", path = path.display(), detail = source)
        }
        ConfigError::Syntax(d) => t!("error.config.syntax", detail = d),
        ConfigError::Watch(d) => t!("error.config.watch", detail = d),
    }
}

/// A failure of the notes.
#[must_use]
pub fn note_error(e: &NoteError) -> String {
    match e {
        NoteError::Io(d) => t!("error.notes.io", detail = d),
        NoteError::InvalidName(n) => t!("error.notes.invalid_name", name = n),
        NoteError::NotFound(n) => t!("error.notes.not_found", name = n),
        NoteError::AlreadyExists(n) => t!("error.notes.exists", name = n),
        NoteError::Conflict => t!("error.notes.conflict").to_owned(),
    }
}

/// A `keybindings.json` that could not be read.
#[must_use]
pub fn import_error(e: &ImportError) -> String {
    match e {
        ImportError::Io { path, source } => {
            t!("error.io", path = path.display(), detail = source)
        }
        ImportError::Format(d) => t!("error.import.format", detail = d),
        ImportError::NotAList => t!("error.import.not_a_list").to_owned(),
    }
}

/// Why a text could not be formatted, with line and column.
#[must_use]
pub fn format_error(e: &FormatError) -> String {
    let what = match &e.kind {
        ErrorKind::Unexpected(c) => t!("error.format.unexpected", char = c),
        ErrorKind::UnexpectedEnd => t!("error.format.end").to_owned(),
        ErrorKind::BadString => t!("error.format.string").to_owned(),
        ErrorKind::BadNumber => t!("error.format.number").to_owned(),
        ErrorKind::TrailingText => t!("error.format.trailing").to_owned(),
        ErrorKind::TooDeep => t!("error.format.too_deep").to_owned(),
        ErrorKind::Syntax(detail) => t!("error.format.syntax", detail = detail),
    };
    t!("error.format.at", what = what, line = e.line, col = e.col)
}

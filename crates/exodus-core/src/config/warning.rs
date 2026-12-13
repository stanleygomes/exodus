//! Non-fatal problems found while reading `config.toml`.

use std::fmt;

/// What went wrong with one field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WarningKind {
    /// The file is not valid TOML; defaults (or the previous config) are used.
    Syntax(String),
    /// A field this version does not know. It is kept in the file untouched.
    UnknownField,
    /// The value is not valid; the default is used.
    InvalidValue(String),
}

/// A listable warning; the settings UI shows these.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Warning {
    /// Dotted path of the field, such as `appearance.mode`; empty for the file.
    pub path: String,
    /// The problem.
    pub kind: WarningKind,
}

impl Warning {
    pub(super) fn invalid(path: String, reason: impl Into<String>) -> Self {
        Self {
            path,
            kind: WarningKind::InvalidValue(reason.into()),
        }
    }

    pub(super) fn unknown(path: String) -> Self {
        Self {
            path,
            kind: WarningKind::UnknownField,
        }
    }
}

impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            WarningKind::Syntax(e) => write!(f, "TOML inválido: {e}"),
            WarningKind::UnknownField => write!(f, "{}: campo desconhecido", self.path),
            WarningKind::InvalidValue(r) => {
                write!(f, "{}: {r}; usando o padrão", self.path)
            }
        }
    }
}

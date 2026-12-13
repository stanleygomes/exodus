//! Non-fatal problems found while reading `config.toml`.
//!
//! Warnings are typed ([`WarningKind`], [`Invalid`]) so the app can show
//! them in the UI language; `Display` is plain English, for logs.

use std::fmt;

/// What went wrong with one field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WarningKind {
    /// The file is not valid TOML; defaults (or the previous config) are used.
    Syntax(String),
    /// A field this version does not know. It is kept in the file untouched.
    UnknownField,
    /// The value is not valid; the default is used.
    InvalidValue(Invalid),
}

/// Why a value was rejected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Invalid {
    /// A table was expected (`[section]`).
    ExpectedTable,
    /// A plain value was expected, not a table or array.
    ExpectedValue,
    /// A string was expected.
    ExpectedText,
    /// `true` or `false` was expected.
    ExpectedBool,
    /// A number was expected.
    ExpectedNumber,
    /// An integer was expected.
    ExpectedInteger,
    /// The number is outside the accepted range.
    OutOfRange {
        /// Lowest accepted value, as written in the file.
        lo: String,
        /// Highest accepted value.
        hi: String,
    },
    /// The text is not one of the accepted choices.
    ExpectedOneOf(Vec<String>),
    /// A `[keybindings]` value is not an action name; the line is ignored.
    ExpectedActionName,
    /// `[[hosts.cached]]` is not a list of tables.
    ExpectedTableList,
    /// Cached hosts without a name or address were skipped.
    HostsSkipped,
    /// `hosts.primary` is gone (the home is the server the app connects
    /// to); ignored.
    PrimaryRemoved,
}

impl fmt::Display for Invalid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ExpectedTable => f.write_str("expected a table"),
            Self::ExpectedValue => f.write_str("expected a plain value"),
            Self::ExpectedText => f.write_str("expected a string"),
            Self::ExpectedBool => f.write_str("expected true or false"),
            Self::ExpectedNumber => f.write_str("expected a number"),
            Self::ExpectedInteger => f.write_str("expected an integer"),
            Self::OutOfRange { lo, hi } => write!(f, "must be between {lo} and {hi}"),
            Self::ExpectedOneOf(all) => write!(f, "expected one of: {}", all.join(", ")),
            Self::ExpectedActionName => f.write_str("expected an action name; line ignored"),
            Self::ExpectedTableList => f.write_str("expected a list of tables"),
            Self::HostsSkipped => f.write_str("hosts without a name or address were skipped"),
            Self::PrimaryRemoved => f.write_str("no longer supported; ignored"),
        }
    }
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
    pub(super) const fn invalid(path: String, reason: Invalid) -> Self {
        Self {
            path,
            kind: WarningKind::InvalidValue(reason),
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
            WarningKind::Syntax(e) => write!(f, "invalid TOML: {e}"),
            WarningKind::UnknownField => write!(f, "{}: unknown field", self.path),
            WarningKind::InvalidValue(r) => {
                write!(f, "{}: {r}; using the default", self.path)
            }
        }
    }
}

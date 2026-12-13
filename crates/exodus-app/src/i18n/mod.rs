//! UI texts in several languages, compiled into the binary.
//!
//! The catalogs live in `crates/exodus-app/locales/<tag>.toml` (`en.toml` is
//! the reference) and `build.rs` turns them into static arrays. A text is
//! looked up with [`t!`](crate::t) (plain or with `{placeholders}`) or
//! [`tp!`](crate::tp) (plural): the key is resolved at compile time, so an
//! unknown key does not build, and the lookup at runtime is one array index.
//!
//! The current language is a global: [`set_locale`] swaps it and the next
//! frame draws in the new language (live switch, no restart).
//! [`Locale::detect`] reads `LC_ALL`/`LC_MESSAGES`/`LANG`; [`Locale::resolve`]
//! applies the `[appearance] language` setting on top.

mod format;

use std::sync::atomic::{AtomicU8, Ordering};

pub use format::{Arg, fill};

/// One catalog entry.
#[derive(Debug, Clone, Copy)]
pub enum Text {
    /// A single text.
    Plain(&'static str),
    /// Plural forms; `zero` is optional and only overrides `0`.
    Plural {
        /// Text for `0`, when the catalog has one.
        zero: Option<&'static str>,
        /// Singular form (per the language's rule).
        one: &'static str,
        /// Every other count.
        other: &'static str,
    },
}

include!(concat!(env!("OUT_DIR"), "/i18n_catalog.rs"));

/// A language with a catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Locale(u8);

/// The language in use (index into `TAGS`). The app's own unit tests
/// start in `pt-BR`, the language their expected texts were written in.
static CURRENT: AtomicU8 = AtomicU8::new(if cfg!(test) { tag_index("pt-BR") } else { 0 });

/// Index of a tag in `TAGS` (0 when absent), usable in `const`.
const fn tag_index(tag: &str) -> u8 {
    let mut i = 0;
    while i < TAGS.len() {
        if matches!(
            cmp(TAGS[i].as_bytes(), tag.as_bytes()),
            std::cmp::Ordering::Equal
        ) {
            return i as u8;
        }
        i += 1;
    }
    0
}

impl Locale {
    /// English, the reference catalog and the fallback.
    pub const ENGLISH: Self = Self(0);

    /// Every language with a catalog, English first.
    pub fn all() -> impl Iterator<Item = Self> {
        (0..TAGS.len()).filter_map(|i| u8::try_from(i).ok().map(Self))
    }

    /// The catalog with exactly this tag (`en`, `pt-BR`).
    #[must_use]
    pub fn from_tag(tag: &str) -> Option<Self> {
        Self::all().find(|l| l.tag() == tag)
    }

    /// Tag of the catalog file (`pt-BR`).
    #[must_use]
    pub fn tag(self) -> &'static str {
        TAGS.get(usize::from(self.0)).copied().unwrap_or("en")
    }

    /// Picks the catalog for a POSIX locale such as `pt_BR.UTF-8`: the same
    /// language and region, else the same language, else English. `C`,
    /// `POSIX` and empty mean English.
    #[must_use]
    pub fn from_posix(value: &str) -> Self {
        let name = value.split(['.', '@']).next().unwrap_or_default();
        let name = name.replace('_', "-");
        let lang = name.split('-').next().unwrap_or_default();
        Self::all()
            .find(|l| l.tag().eq_ignore_ascii_case(&name))
            .or_else(|| {
                Self::all().find(|l| {
                    let tag_lang = l.tag().split('-').next().unwrap_or_default();
                    !lang.is_empty() && tag_lang.eq_ignore_ascii_case(lang)
                })
            })
            .unwrap_or(Self::ENGLISH)
    }

    /// The system language: the first non-empty of `LC_ALL`,
    /// `LC_MESSAGES` and `LANG`.
    #[must_use]
    pub fn detect() -> Self {
        let value = ["LC_ALL", "LC_MESSAGES", "LANG"]
            .iter()
            .filter_map(|k| std::env::var(k).ok())
            .find(|v| !v.is_empty())
            .unwrap_or_default();
        Self::from_posix(&value)
    }

    /// The `[appearance] language` setting: `auto` (or unknown) follows
    /// the system, otherwise a catalog tag.
    #[must_use]
    pub fn resolve(setting: &str) -> Self {
        Self::from_tag(setting).unwrap_or_else(Self::detect)
    }

    /// Plural category for `n` (CLDR, integers): Portuguese and French
    /// count 0 and 1 as singular; English and most others only 1. A new
    /// language with other rules (Slavic, Arabic) needs a line here.
    fn is_one(self, n: u64) -> bool {
        match self.tag().split('-').next().unwrap_or_default() {
            "pt" | "fr" => n <= 1,
            _ => n == 1,
        }
    }
}

/// The language in use.
#[must_use]
pub fn locale() -> Locale {
    Locale(CURRENT.load(Ordering::Relaxed))
}

/// Switches the language; returns whether it changed (redraw if so).
pub fn set_locale(locale: Locale) -> bool {
    CURRENT.swap(locale.0, Ordering::Relaxed) != locale.0
}

/// Index of a plain key; a compile error inside `const { }` when unknown.
#[must_use]
#[allow(clippy::panic)] // Only evaluated in `const` blocks: a build error, never a runtime panic.
pub const fn key(name: &str) -> usize {
    match find(name) {
        Some(i) if !PLURAL[i] => i,
        Some(_) => panic!("plural i18n key: use tp!"),
        None => panic!("unknown i18n key (add it to locales/en.toml)"),
    }
}

/// Index of a plural key; a compile error inside `const { }` otherwise.
#[must_use]
#[allow(clippy::panic)] // Only evaluated in `const` blocks: a build error, never a runtime panic.
pub const fn plural_key(name: &str) -> usize {
    match find(name) {
        Some(i) if PLURAL[i] => i,
        Some(_) => panic!("plain i18n key: use t!"),
        None => panic!("unknown i18n key (add it to locales/en.toml)"),
    }
}

/// Binary search over the sorted keys, usable in `const`.
const fn find(name: &str) -> Option<usize> {
    let (mut lo, mut hi) = (0, KEYS.len());
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        match cmp(KEYS[mid].as_bytes(), name.as_bytes()) {
            std::cmp::Ordering::Less => lo = mid + 1,
            std::cmp::Ordering::Greater => hi = mid,
            std::cmp::Ordering::Equal => return Some(mid),
        }
    }
    None
}

/// Byte-wise string order (same as `str::cmp`), usable in `const`.
const fn cmp(a: &[u8], b: &[u8]) -> std::cmp::Ordering {
    let mut i = 0;
    while i < a.len() && i < b.len() {
        if a[i] != b[i] {
            return if a[i] < b[i] {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Greater
            };
        }
        i += 1;
    }
    if a.len() < b.len() {
        std::cmp::Ordering::Less
    } else if a.len() > b.len() {
        std::cmp::Ordering::Greater
    } else {
        std::cmp::Ordering::Equal
    }
}

/// The text of a plain key in a given language.
#[must_use]
pub fn text_in(locale: Locale, key: usize) -> &'static str {
    match TEXTS
        .get(usize::from(locale.0))
        .and_then(|texts| texts.get(key))
    {
        Some(Text::Plain(s)) => s,
        Some(Text::Plural { other, .. }) => other,
        None => "",
    }
}

/// The text of a plain key in the current language.
#[must_use]
pub fn text(key: usize) -> &'static str {
    text_in(locale(), key)
}

/// The plural form for `n` in a given language, with `{count}` and the
/// other placeholders filled.
#[must_use]
pub fn plural_in(locale: Locale, key: usize, n: u64, args: &[Arg<'_>]) -> String {
    let template = match TEXTS
        .get(usize::from(locale.0))
        .and_then(|texts| texts.get(key))
    {
        Some(Text::Plural { zero: Some(z), .. }) if n == 0 => z,
        Some(Text::Plural { one, other, .. }) => {
            if locale.is_one(n) {
                one
            } else {
                other
            }
        }
        Some(Text::Plain(s)) => s,
        None => "",
    };
    let count = n.to_string();
    let mut all: Vec<Arg<'_>> = vec![("count", &count)];
    all.extend_from_slice(args);
    fill(template, &all)
}

/// [`plural_in`] in the current language.
#[must_use]
pub fn plural(key: usize, n: u64, args: &[Arg<'_>]) -> String {
    plural_in(locale(), key, n, args)
}

/// A list in prose: `a`, `a and b`, `a, b and c` (the last joint comes
/// from `common.list_and`).
#[must_use]
pub fn join_and(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => {
            let head = rest.join(", ");
            fill(
                text(const { key("common.list_and") }),
                &[("a", &head), ("b", last)],
            )
        }
    }
}

/// Every catalog key (tests: orphan and usage checks).
#[must_use]
pub fn keys() -> &'static [&'static str] {
    &KEYS
}

/// A UI text: `t!("sidebar.new_tab")` is a `&'static str`;
/// `t!("git.ahead", n = 3)` fills `{n}` and returns a `String`.
#[macro_export]
macro_rules! t {
    ($key:literal) => {
        $crate::i18n::text(const { $crate::i18n::key($key) })
    };
    ($key:literal, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::i18n::fill(
            $crate::i18n::text(const { $crate::i18n::key($key) }),
            &[$((stringify!($name), &$value as &dyn ::std::fmt::Display)),+],
        )
    };
}

/// A plural UI text: `tp!("agent.need_you", n)` picks the form for `n` and
/// fills `{count}` (plus any `name = value` given after it).
#[macro_export]
macro_rules! tp {
    ($key:literal, $n:expr $(, $name:ident = $value:expr)* $(,)?) => {
        $crate::i18n::plural(
            const { $crate::i18n::plural_key($key) },
            ::std::convert::TryInto::<u64>::try_into($n).unwrap_or(u64::MAX),
            &[$((stringify!($name), &$value as &dyn ::std::fmt::Display)),*],
        )
    };
}

// After the macros: textual scope.
pub mod core_text;

#[cfg(test)]
mod tests;

//! A key chord independent of any UI toolkit; the app converts it.

use std::fmt;

/// Error parsing a key such as `ctrl+shift+t`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum KeyError {
    /// Empty text or a missing key after the modifiers.
    #[error("tecla vazia")]
    Empty,
    /// A word before the last `+` that is not a modifier.
    #[error("modificador desconhecido `{0}`")]
    UnknownModifier(String),
    /// The same modifier twice.
    #[error("modificador `{0}` repetido")]
    DuplicateModifier(String),
    /// The last part is not a key.
    #[error("tecla desconhecida `{0}`")]
    UnknownKey(String),
    /// A printable key alone would steal typing from the terminal.
    #[error("`{0}` precisa de ctrl, alt ou super")]
    NeedsModifier(String),
}

/// Modifier set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Modifiers {
    /// Control.
    pub ctrl: bool,
    /// Alt.
    pub alt: bool,
    /// Shift.
    pub shift: bool,
    /// Super (the logo key; the GNOME overview uses it, so use sparingly).
    pub super_key: bool,
}

/// Non-printable keys with a stable name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Named {
    /// `pageup`
    PageUp,
    /// `pagedown`
    PageDown,
    /// `home`
    Home,
    /// `end`
    End,
    /// `up`
    Up,
    /// `down`
    Down,
    /// `left`
    Left,
    /// `right`
    Right,
    /// `enter`
    Enter,
    /// `tab`
    Tab,
    /// `escape`
    Escape,
    /// `space`
    Space,
    /// `backspace`
    Backspace,
    /// `delete`
    Delete,
    /// `insert`
    Insert,
}

const NAMED: [(Named, &str, &[&str]); 15] = [
    (Named::PageUp, "pageup", &["pgup"]),
    (Named::PageDown, "pagedown", &["pgdn", "pgdown"]),
    (Named::Home, "home", &[]),
    (Named::End, "end", &[]),
    (Named::Up, "up", &[]),
    (Named::Down, "down", &[]),
    (Named::Left, "left", &[]),
    (Named::Right, "right", &[]),
    (Named::Enter, "enter", &["return"]),
    (Named::Tab, "tab", &[]),
    (Named::Escape, "escape", &["esc"]),
    (Named::Space, "space", &[]),
    (Named::Backspace, "backspace", &[]),
    (Named::Delete, "delete", &["del"]),
    (Named::Insert, "insert", &["ins"]),
];

/// The non-modifier part of a chord.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyCode {
    /// A printable character, lowercase (`t`, `1`, `,`, `=`).
    Char(char),
    /// `f1` to `f24`.
    F(u8),
    /// A named key.
    Named(Named),
}

/// A normalized chord. Equal chords parse from any spelling
/// (`Ctrl+Shift+T` and `shift+ctrl+t`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Key {
    /// Modifiers.
    pub modifiers: Modifiers,
    /// The key.
    pub code: KeyCode,
}

impl Key {
    /// Parse `ctrl+shift+t`, `alt+1`, `ctrl+,`, `ctrl++`, `shift+pageup`...
    pub fn parse(text: &str) -> Result<Key, KeyError> {
        let lower = text.trim().to_lowercase();
        let (mods, key) = split(&lower)?;
        let mut modifiers = Modifiers::default();
        for word in mods {
            let slot = match word {
                "ctrl" | "control" => &mut modifiers.ctrl,
                "alt" | "option" => &mut modifiers.alt,
                "shift" => &mut modifiers.shift,
                "super" | "meta" | "win" => &mut modifiers.super_key,
                other => return Err(KeyError::UnknownModifier(other.to_owned())),
            };
            if std::mem::replace(slot, true) {
                return Err(KeyError::DuplicateModifier(word.to_owned()));
            }
        }
        let code = parse_code(key)?;
        let printable = matches!(code, KeyCode::Char(_));
        if printable && !(modifiers.ctrl || modifiers.alt || modifiers.super_key) {
            return Err(KeyError::NeedsModifier(lower));
        }
        Ok(Key { modifiers, code })
    }
}

/// Split into modifier words and the key, keeping a literal `+` key.
fn split(text: &str) -> Result<(Vec<&str>, &str), KeyError> {
    let (head, key) = match text.strip_suffix('+') {
        Some("") => return Ok((Vec::new(), "+")),
        Some(head) => (head.strip_suffix('+').ok_or(KeyError::Empty)?, "+"),
        None => match text.rsplit_once('+') {
            Some((head, key)) => (head, key),
            None => ("", text),
        },
    };
    if key.is_empty() {
        return Err(KeyError::Empty);
    }
    let words = head
        .split('+')
        .filter(|w| !w.is_empty())
        .map(str::trim)
        .collect();
    Ok((words, key))
}

fn parse_code(key: &str) -> Result<KeyCode, KeyError> {
    let named = NAMED
        .iter()
        .find(|(_, n, aliases)| *n == key || aliases.contains(&key));
    if let Some((named, _, _)) = named {
        return Ok(KeyCode::Named(*named));
    }
    let function = key.strip_prefix('f').and_then(|n| n.parse::<u8>().ok());
    if let Some(n) = function.filter(|n| (1..=24).contains(n) && key == format!("f{n}")) {
        return Ok(KeyCode::F(n));
    }
    let mut chars = key.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if !c.is_whitespace() && !c.is_control() => Ok(KeyCode::Char(c)),
        _ => Err(KeyError::UnknownKey(key.to_owned())),
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let m = self.modifiers;
        for (on, name) in [
            (m.ctrl, "ctrl"),
            (m.alt, "alt"),
            (m.shift, "shift"),
            (m.super_key, "super"),
        ] {
            if on {
                write!(f, "{name}+")?;
            }
        }
        match self.code {
            KeyCode::Char(c) => write!(f, "{c}"),
            KeyCode::F(n) => write!(f, "f{n}"),
            KeyCode::Named(n) => {
                let name = NAMED
                    .iter()
                    .find(|(x, _, _)| *x == n)
                    .map_or("", |(_, s, _)| s);
                f.write_str(name)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn norm(text: &str) -> String {
        Key::parse(text)
            .map(|k| k.to_string())
            .unwrap_or_else(|e| e.to_string())
    }

    #[test]
    fn normalizes_spelling() {
        assert_eq!(norm("Ctrl+Shift+T"), "ctrl+shift+t");
        assert_eq!(norm("shift+control+t"), "ctrl+shift+t");
        assert_eq!(norm("alt+1"), "alt+1");
        assert_eq!(norm("ctrl+,"), "ctrl+,");
        assert_eq!(norm("ctrl++"), "ctrl++");
        assert_eq!(norm("ctrl+shift+PgUp"), "ctrl+shift+pageup");
        assert_eq!(norm("f5"), "f5");
        assert_eq!(norm("  alt+f12 "), "alt+f12");
    }

    #[test]
    fn explains_errors() {
        assert_eq!(norm(""), "tecla vazia");
        assert_eq!(norm("ctrl+"), "tecla vazia");
        assert_eq!(norm("hyper+t"), "modificador desconhecido `hyper`");
        assert_eq!(norm("ctrl+ctrl+t"), "modificador `ctrl` repetido");
        assert_eq!(norm("ctrl+banana"), "tecla desconhecida `banana`");
        assert_eq!(norm("ctrl+f99"), "tecla desconhecida `f99`");
        assert_eq!(norm("t"), "`t` precisa de ctrl, alt ou super");
        assert_eq!(norm("shift+t"), "`shift+t` precisa de ctrl, alt ou super");
    }

    #[test]
    fn equal_chords_compare_equal() {
        assert_eq!(Key::parse("ctrl+shift+t"), Key::parse("SHIFT+CTRL+T"));
    }
}

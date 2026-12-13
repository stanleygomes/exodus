//! Teclas da busca: o atalho que abre (ação `terminal.find` do mapa de
//! atalhos do `exodus-core`) e o que cada tecla faz com a barra aberta.

use std::sync::LazyLock;

use exodus_core::keymap::{Action, Keymap};
use gpui::Keystroke;

use crate::app::keys::to_key;

/// Mapa padrão (o M7 troca pelo do `config.toml`).
static KEYMAP: LazyLock<Keymap> = LazyLock::new(Keymap::defaults);

/// O que uma tecla faz com a barra aberta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FindKey {
    /// Esc: fecha.
    Close,
    /// Enter / F3: próxima (mais antiga).
    Next,
    /// Shift+Enter / Shift+F3: anterior (mais nova).
    Prev,
    /// Apaga um caractere.
    Backspace,
    /// Alt+C: maiúsculas exatas.
    ToggleCase,
    /// Ctrl+Shift+V: cola no campo.
    Paste,
    /// Texto digitado.
    Insert(String),
    /// Segue o caminho normal (copiar a seleção).
    Pass,
    /// Engolida: não vai para o terminal com a barra aberta.
    Ignore,
}

/// `true` se a tecla é o atalho de buscar no terminal.
#[must_use]
pub fn is_find(k: &Keystroke) -> bool {
    to_key(k).is_some_and(|key| KEYMAP.lookup(&key) == Some(Action::TerminalFind))
}

/// O que `k` faz com a barra aberta.
#[must_use]
pub fn classify(k: &Keystroke) -> FindKey {
    let m = &k.modifiers;
    let plain = !m.control && !m.alt && !m.platform;
    match k.key.as_str() {
        "escape" => return FindKey::Close,
        "enter" | "f3" if m.shift => return FindKey::Prev,
        "enter" | "f3" => return FindKey::Next,
        "backspace" if plain => return FindKey::Backspace,
        "c" if m.alt && !m.control => return FindKey::ToggleCase,
        "c" if m.control && m.shift => return FindKey::Pass,
        "v" if m.control && m.shift => return FindKey::Paste,
        _ => {}
    }
    match &k.key_char {
        Some(text) if plain && !text.is_empty() && !text.chars().any(char::is_control) => {
            FindKey::Insert(text.clone())
        }
        _ => FindKey::Ignore,
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Keystroke, Modifiers};

    use super::{FindKey, classify, is_find};

    fn ks(key: &str, ch: Option<&str>, modifiers: Modifiers) -> Keystroke {
        Keystroke {
            modifiers,
            key: key.into(),
            key_char: ch.map(Into::into),
        }
    }

    fn ctrl_shift() -> Modifiers {
        Modifiers {
            control: true,
            shift: true,
            ..Modifiers::none()
        }
    }

    #[test]
    fn ctrl_shift_f_abre() {
        assert!(is_find(&ks("f", None, ctrl_shift())));
        assert!(!is_find(&ks("f", Some("f"), Modifiers::none())));
        assert!(!is_find(&ks("f", None, Modifiers::control())));
    }

    #[test]
    fn teclas_da_barra() {
        let none = Modifiers::none();
        assert_eq!(classify(&ks("escape", None, none)), FindKey::Close);
        assert_eq!(classify(&ks("enter", None, none)), FindKey::Next);
        assert_eq!(classify(&ks("f3", None, none)), FindKey::Next);
        assert_eq!(
            classify(&ks("enter", None, Modifiers::shift())),
            FindKey::Prev
        );
        assert_eq!(classify(&ks("f3", None, Modifiers::shift())), FindKey::Prev);
        assert_eq!(classify(&ks("backspace", None, none)), FindKey::Backspace);
        assert_eq!(
            classify(&ks("a", Some("A"), Modifiers::shift())),
            FindKey::Insert("A".into())
        );
        assert_eq!(
            classify(&ks("c", None, Modifiers::alt())),
            FindKey::ToggleCase
        );
        assert_eq!(classify(&ks("c", None, ctrl_shift())), FindKey::Pass);
        assert_eq!(classify(&ks("v", None, ctrl_shift())), FindKey::Paste);
        assert_eq!(
            classify(&ks("c", Some("c"), Modifiers::control())),
            FindKey::Ignore
        );
    }
}

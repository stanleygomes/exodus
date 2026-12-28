//! Tecla → ação do editor pelo mapa redefinível (`editor.*` do
//! `exodus_core::keymap`), sem estado. Navegação com Shift estende a
//! seleção: a tecla é procurada também sem o Shift.

use exodus_core::keymap::{Action, EditorAction, Key, Keymap};

use crate::text_edit::keys::Command;

/// O que a tecla pede.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorKey {
    /// Um comando do editor de texto.
    Command(Command),
    /// Algo da aba: salvar, buscar, substituir, ir para linha.
    Tab(EditorAction),
}

/// A ação do editor para a tecla, se houver.
#[must_use]
pub fn resolve(keymap: &Keymap, key: Key) -> Option<EditorKey> {
    if let Some(Action::Editor(e)) = keymap.lookup(&key) {
        return Some(to_key(e, false));
    }
    if !key.modifiers.shift {
        return None;
    }
    let mut plain = key;
    plain.modifiers.shift = false;
    match keymap.lookup(&plain) {
        Some(Action::Editor(e)) if e.is_navigation() => Some(to_key(e, true)),
        _ => None,
    }
}

fn to_key(e: EditorAction, extend: bool) -> EditorKey {
    use EditorAction as E;
    let cmd = match e {
        E::Save | E::Find | E::Replace | E::GotoLine | E::Format | E::MarkdownPreview => {
            return EditorKey::Tab(e);
        }
        E::Undo => Command::Undo,
        E::Redo => Command::Redo,
        E::SelectNext => Command::SelectNext,
        E::ToggleComment => Command::ToggleComment,
        E::MoveLineUp => Command::MoveLines { up: true },
        E::MoveLineDown => Command::MoveLines { up: false },
        E::CopyLineUp => Command::CopyLines { up: true },
        E::CopyLineDown => Command::CopyLines { up: false },
        E::Outdent => Command::Outdent,
        E::ToggleWrap => Command::ToggleWrap,
        E::DocStart => Command::Home { extend, doc: true },
        E::DocEnd => Command::End { extend, doc: true },
        E::WordLeft => Command::Left { extend, word: true },
        E::WordRight => Command::Right { extend, word: true },
        E::LineStart => Command::Home { extend, doc: false },
        E::LineEnd => Command::End { extend, doc: false },
        E::PageUp => Command::PageUp { extend },
        E::PageDown => Command::PageDown { extend },
    };
    EditorKey::Command(cmd)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(map: &Keymap, k: &str) -> Option<EditorKey> {
        resolve(map, Key::parse(k).unwrap())
    }

    #[test]
    fn atalhos_padrao_e_shift_estende() {
        let map = Keymap::defaults();
        assert_eq!(r(&map, "ctrl+s"), Some(EditorKey::Tab(EditorAction::Save)));
        assert_eq!(
            r(&map, "ctrl+d"),
            Some(EditorKey::Command(Command::SelectNext))
        );
        assert_eq!(
            r(&map, "ctrl+shift+home"),
            Some(EditorKey::Command(Command::Home {
                extend: true,
                doc: true
            }))
        );
        assert_eq!(
            r(&map, "shift+alt+down"),
            Some(EditorKey::Command(Command::CopyLines { up: false }))
        );
        assert_eq!(r(&map, "ctrl+shift+s"), None, "salvar não estende");
        assert_eq!(r(&map, "ctrl+shift+k"), None, "busca global é da casca");
    }

    #[test]
    fn redefinir_no_config_vale_no_editor() {
        let raw = [
            ("ctrl+alt+g".to_owned(), "editor.goto_line".to_owned()),
            ("ctrl+g".to_owned(), "none".to_owned()),
        ];
        let map = Keymap::from_overrides(&raw.into_iter().collect());
        assert_eq!(
            r(&map, "ctrl+alt+g"),
            Some(EditorKey::Tab(EditorAction::GotoLine))
        );
        assert_eq!(r(&map, "ctrl+g"), None);
    }
}

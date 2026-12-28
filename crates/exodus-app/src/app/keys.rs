//! Atalhos da casca: tecla do GPUI → `exodus_core::keymap::Key` → ação.
//!
//! Só as ações da casca são tomadas aqui (abas, sessões, busca, lateral,
//! configurações e zoom da fonte); copiar/colar e buscar no terminal
//! continuam com o terminal, e o resto vai cru para ele.

use exodus_core::keymap::{Action, Key, KeyCode, Keymap, Modifiers, Named};
use gpui::{KeyDownEvent, Keystroke};

use crate::terminal_view::keys::unshifted;

/// A tecla do GPUI no formato do keymap. O GPUI tira o Shift dos símbolos
/// (`ctrl-shift-=` chega como `ctrl-+`): o Shift volta e o símbolo vira a
/// tecla de baixo (layout US).
#[must_use]
pub fn to_key(k: &Keystroke) -> Option<Key> {
    let m = &k.modifiers;
    let mut modifiers = Modifiers {
        ctrl: m.control,
        alt: m.alt,
        shift: m.shift,
        super_key: m.platform,
    };
    let mut chars = k.key.chars();
    let code = match (chars.next(), chars.next()) {
        (Some(c), None) => match unshifted(c) {
            Some(base) => {
                modifiers.shift = true;
                KeyCode::Char(base)
            }
            None => KeyCode::Char(c.to_ascii_lowercase()),
        },
        _ => named(&k.key)?,
    };
    Some(Key { modifiers, code })
}

fn named(key: &str) -> Option<KeyCode> {
    let n = match key {
        "pageup" => Named::PageUp,
        "pagedown" => Named::PageDown,
        "home" => Named::Home,
        "end" => Named::End,
        "up" => Named::Up,
        "down" => Named::Down,
        "left" => Named::Left,
        "right" => Named::Right,
        "enter" => Named::Enter,
        "tab" => Named::Tab,
        "escape" => Named::Escape,
        "space" => Named::Space,
        "backspace" => Named::Backspace,
        "delete" => Named::Delete,
        "insert" => Named::Insert,
        f if f.starts_with('f') => return f[1..].parse().ok().map(KeyCode::F),
        _ => return None,
    };
    Some(KeyCode::Named(n))
}

/// A ação da casca para a tecla, se for uma.
#[must_use]
pub fn shell_action(keymap: &Keymap, k: &Keystroke) -> Option<Action> {
    let action = keymap.lookup(&to_key(k)?)?;
    is_shell(action).then_some(action)
}

/// O que a casca faz com uma tecla que é dela.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellKey {
    /// Executa a ação.
    Run(Action),
    /// Repetição de tecla segurada: engole sem executar (segurar
    /// Ctrl+Shift+W não fecha aba após aba, nem T cria dezenas).
    Swallow,
}

/// Decide o que fazer com o evento: `None` = não é da casca (vai ao
/// terminal). Com o programa na tela alternativa (`alt_screen`: vim, mc,
/// weechat), Alt+1..9 é dele.
#[must_use]
pub fn shell_key(keymap: &Keymap, e: &KeyDownEvent, alt_screen: bool) -> Option<ShellKey> {
    let action = shell_action(keymap, &e.keystroke)?;
    if alt_screen && matches!(action, Action::TabGoto(_)) {
        return None;
    }
    Some(if e.is_held {
        ShellKey::Swallow
    } else {
        ShellKey::Run(action)
    })
}

const fn is_shell(action: Action) -> bool {
    matches!(
        action,
        Action::TabNew
            | Action::TabClose
            | Action::PaneSplitRight
            | Action::PaneSplitDown
            | Action::PaneClose
            | Action::PaneZoom
            | Action::PaneFocusLeft
            | Action::PaneFocusRight
            | Action::PaneFocusUp
            | Action::PaneFocusDown
            | Action::PaneResizeLeft
            | Action::PaneResizeRight
            | Action::PaneResizeUp
            | Action::PaneResizeDown
            | Action::TabReopen
            | Action::TabNext
            | Action::TabPrev
            | Action::TabGoto(_)
            | Action::SessionNew
            | Action::SessionSwitch
            | Action::FileQuickOpen
            | Action::SidebarToggle
            | Action::PanelToggle
            | Action::AgentNextWaiting
            | Action::Settings
            | Action::FontBigger
            | Action::FontSmaller
            | Action::FontReset
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ks(text: &'static str) -> Keystroke {
        Keystroke::parse(text).unwrap()
    }

    #[test]
    fn atalhos_padrao_da_casca() {
        let map = Keymap::defaults();
        let cases = [
            ("ctrl-shift-t", Some(Action::TabReopen)),
            ("ctrl-shift-w", Some(Action::PaneClose)),
            ("ctrl-t", Some(Action::TabNew)),
            ("ctrl-shift-d", Some(Action::PaneSplitRight)),
            ("ctrl-alt-left", Some(Action::PaneFocusLeft)),
            ("ctrl-alt-shift-down", Some(Action::PaneResizeDown)),
            ("ctrl-shift-n", Some(Action::SessionNew)),
            ("ctrl-k", Some(Action::SessionSwitch)),
            ("ctrl-shift-k", Some(Action::SessionSwitch)),
            ("ctrl-shift-b", Some(Action::SidebarToggle)),
            ("ctrl-shift-pagedown", Some(Action::TabNext)),
            ("alt-3", Some(Action::TabGoto(3))),
            // Do terminal, não da casca.
            ("ctrl-shift-c", None),
            ("ctrl-shift-f", None),
            ("ctrl-r", None),
            ("a", None),
        ];
        for (text, want) in cases {
            assert_eq!(shell_action(&map, &ks(text)), want, "{text}");
        }
    }

    fn down(text: &'static str, is_held: bool) -> KeyDownEvent {
        KeyDownEvent {
            keystroke: ks(text),
            is_held,
            prefer_character_input: false,
        }
    }

    #[test]
    fn repeticao_de_tecla_nao_executa_acao_da_casca() {
        let map = Keymap::defaults();
        for text in ["ctrl-shift-w", "ctrl-shift-t", "ctrl-shift-n", "alt-2"] {
            assert!(
                matches!(
                    shell_key(&map, &down(text, false), false),
                    Some(ShellKey::Run(_))
                ),
                "{text}"
            );
            assert_eq!(
                shell_key(&map, &down(text, true), false),
                Some(ShellKey::Swallow),
                "{text}"
            );
        }
        assert_eq!(shell_key(&map, &down("a", true), false), None);
    }

    #[test]
    fn alt_numero_vai_ao_programa_na_tela_alternativa() {
        let map = Keymap::defaults();
        assert_eq!(shell_key(&map, &down("alt-3", false), true), None);
        assert_eq!(shell_key(&map, &down("alt-3", true), true), None);
        assert_eq!(
            shell_key(&map, &down("ctrl-shift-t", false), true),
            Some(ShellKey::Run(Action::TabReopen))
        );
    }

    #[test]
    fn simbolo_sem_shift_volta_a_tecla_de_baixo() {
        let key = to_key(&ks("ctrl-+")).unwrap();
        assert_eq!(key, Key::parse("ctrl+shift+=").unwrap());
    }
}

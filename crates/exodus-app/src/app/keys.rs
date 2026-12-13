//! Atalhos da casca: tecla do GPUI → `exodus_core::keymap::Key` → ação.
//!
//! Só as ações da casca são tomadas aqui (abas, sessões, busca, lateral);
//! copiar/colar, buscar no terminal e fonte continuam com o terminal, e o
//! resto vai cru para ele.

use exodus_core::keymap::{Action, Key, KeyCode, Keymap, Modifiers, Named};
use gpui::Keystroke;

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

const fn is_shell(action: Action) -> bool {
    matches!(
        action,
        Action::TabNew
            | Action::TabClose
            | Action::TabReopen
            | Action::TabNext
            | Action::TabPrev
            | Action::TabGoto(_)
            | Action::SessionNew
            | Action::SessionSwitch
            | Action::SidebarToggle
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
            ("ctrl-shift-t", Some(Action::TabNew)),
            ("ctrl-shift-w", Some(Action::TabClose)),
            ("ctrl-shift-n", Some(Action::SessionNew)),
            ("ctrl-shift-k", Some(Action::SessionSwitch)),
            ("ctrl-shift-b", Some(Action::SidebarToggle)),
            ("ctrl-shift-pagedown", Some(Action::TabNext)),
            ("alt-3", Some(Action::TabGoto(3))),
            // Do terminal, não da casca.
            ("ctrl-shift-c", None),
            ("ctrl-shift-f", None),
            ("ctrl-t", None),
            ("a", None),
        ];
        for (text, want) in cases {
            assert_eq!(shell_action(&map, &ks(text)), want, "{text}");
        }
    }

    #[test]
    fn simbolo_sem_shift_volta_a_tecla_de_baixo() {
        let key = to_key(&ks("ctrl-+")).unwrap();
        assert_eq!(key, Key::parse("ctrl+shift+=").unwrap());
    }
}

//! Teclas do GPUI → `client.key` do Rex.
//!
//! O GPUI entrega a tecla pelo nome no layout (`a`, `!`, `enter`), não pelo
//! código físico. O Rex quer o código W3C (`key_a`, `digit_1`, `enter`):
//! a conversão assume a posição das teclas no layout US, que é o que o
//! servidor usa para casar atalhos; o texto digitado vai em `text`.

use exodus_core::keymap::{Action, Keymap};
use exodus_proto::KeyInput;
use gpui::Keystroke;

/// Atalhos do próprio app (Ctrl+Shift+…). O resto vai cru pro terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    /// Ctrl+Shift+C.
    Copy,
    /// Ctrl+Shift+V.
    Paste,
}

/// Atalho do app, se a tecla for um (pelo mapa em uso: `copy`/`paste`,
/// padrão Ctrl+Shift+C/V).
#[must_use]
pub fn shortcut(keymap: &Keymap, k: &Keystroke) -> Option<Shortcut> {
    match keymap.lookup(&crate::app::keys::to_key(k)?)? {
        Action::Copy => Some(Shortcut::Copy),
        Action::Paste => Some(Shortcut::Paste),
        _ => None,
    }
}

/// Converte uma tecla. `repeat` = tecla segurada.
#[must_use]
pub fn to_key_input(k: &Keystroke, repeat: bool) -> KeyInput {
    let (code, base, shifted) = physical(&k.key);
    let shift = k.modifiers.shift || shifted;
    let text = k.key_char.clone().unwrap_or_default();
    let consumed = shift && !text.is_empty() && base.is_some_and(|b| !text.starts_with(b));
    KeyInput {
        key: code.to_owned(),
        mods: mods(shift, k),
        consumed_mods: if consumed {
            "shift".into()
        } else {
            String::new()
        },
        unshifted_codepoint: base.map_or(0, u32::from),
        text,
        composing: false,
        action: if repeat { "repeat" } else { "press" }.to_owned(),
    }
}

/// Texto confirmado pelo método de entrada (IME, compose).
#[must_use]
pub fn text_input(text: &str) -> KeyInput {
    KeyInput {
        key: "unidentified".into(),
        mods: String::new(),
        consumed_mods: String::new(),
        text: text.to_owned(),
        unshifted_codepoint: 0,
        composing: false,
        action: "press".into(),
    }
}

fn mods(shift: bool, k: &Keystroke) -> String {
    let m = &k.modifiers;
    let names = [
        (shift, "shift"),
        (m.control, "ctrl"),
        (m.alt, "alt"),
        (m.platform, "super"),
    ];
    let on: Vec<&str> = names.iter().filter(|(b, _)| *b).map(|(_, n)| *n).collect();
    on.join("+")
}

/// Símbolos com Shift no layout US: (símbolo, tecla sem Shift).
const SHIFTED: [(char, char); 21] = [
    ('!', '1'),
    ('@', '2'),
    ('#', '3'),
    ('$', '4'),
    ('%', '5'),
    ('^', '6'),
    ('&', '7'),
    ('*', '8'),
    ('(', '9'),
    (')', '0'),
    ('_', '-'),
    ('+', '='),
    ('{', '['),
    ('}', ']'),
    ('|', '\\'),
    (':', ';'),
    ('"', '\''),
    ('~', '`'),
    ('<', ','),
    ('>', '.'),
    ('?', '/'),
];

/// O caractere sem Shift no layout US (`!` → `1`), se `c` for um símbolo
/// com Shift.
#[must_use]
pub fn unshifted(c: char) -> Option<char> {
    SHIFTED.iter().find(|(s, _)| *s == c).map(|&(_, b)| b)
}

/// (código W3C, codepoint sem Shift, veio de um símbolo com Shift).
fn physical(key: &str) -> (&'static str, Option<char>, bool) {
    let mut chars = key.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        return single_char(c);
    }
    (named(key), named_codepoint(key), false)
}

fn single_char(c: char) -> (&'static str, Option<char>, bool) {
    let (base, shifted) = match SHIFTED.iter().find(|(s, _)| *s == c) {
        Some(&(_, b)) => (b, true),
        None => (c.to_ascii_lowercase(), false),
    };
    (char_code(base), Some(base), shifted)
}

fn char_code(c: char) -> &'static str {
    const LETTERS: [&str; 26] = [
        "key_a", "key_b", "key_c", "key_d", "key_e", "key_f", "key_g", "key_h", "key_i", "key_j",
        "key_k", "key_l", "key_m", "key_n", "key_o", "key_p", "key_q", "key_r", "key_s", "key_t",
        "key_u", "key_v", "key_w", "key_x", "key_y", "key_z",
    ];
    const DIGITS: [&str; 10] = [
        "digit_0", "digit_1", "digit_2", "digit_3", "digit_4", "digit_5", "digit_6", "digit_7",
        "digit_8", "digit_9",
    ];
    match c {
        'a'..='z' => LETTERS[(c as usize) - ('a' as usize)],
        '0'..='9' => DIGITS[(c as usize) - ('0' as usize)],
        '-' => "minus",
        '=' => "equal",
        '[' => "bracket_left",
        ']' => "bracket_right",
        '\\' => "backslash",
        ';' => "semicolon",
        '\'' => "quote",
        '`' => "backquote",
        ',' => "comma",
        '.' => "period",
        '/' => "slash",
        ' ' => "space",
        _ => "unidentified",
    }
}

fn named(key: &str) -> &'static str {
    const F: [&str; 24] = [
        "f1", "f2", "f3", "f4", "f5", "f6", "f7", "f8", "f9", "f10", "f11", "f12", "f13", "f14",
        "f15", "f16", "f17", "f18", "f19", "f20", "f21", "f22", "f23", "f24",
    ];
    if let Some(n) = key.strip_prefix('f').and_then(|n| n.parse::<usize>().ok()) {
        return n
            .checked_sub(1)
            .and_then(|i| F.get(i))
            .copied()
            .unwrap_or("unidentified");
    }
    match key {
        "enter" => "enter",
        "tab" => "tab",
        "space" => "space",
        "backspace" => "backspace",
        "delete" => "delete",
        "escape" => "escape",
        "insert" => "insert",
        "home" => "home",
        "end" => "end",
        "pageup" => "page_up",
        "pagedown" => "page_down",
        "left" => "arrow_left",
        "right" => "arrow_right",
        "up" => "arrow_up",
        "down" => "arrow_down",
        "menu" => "context_menu",
        _ => "unidentified",
    }
}

fn named_codepoint(key: &str) -> Option<char> {
    match key {
        "space" => Some(' '),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::Modifiers;

    fn ks(key: &str, ch: Option<&str>, m: Modifiers) -> Keystroke {
        Keystroke {
            modifiers: m,
            key: key.into(),
            key_char: ch.map(Into::into),
        }
    }

    #[test]
    fn letra_simples_e_maiuscula() {
        let k = to_key_input(&ks("a", Some("a"), Modifiers::none()), false);
        assert_eq!(
            (k.key.as_str(), k.mods.as_str(), k.text.as_str()),
            ("key_a", "", "a")
        );
        assert_eq!(k.unshifted_codepoint, u32::from('a'));
        let k = to_key_input(&ks("a", Some("A"), Modifiers::shift()), true);
        assert_eq!(
            (k.mods.as_str(), k.consumed_mods.as_str()),
            ("shift", "shift")
        );
        assert_eq!((k.text.as_str(), k.action.as_str()), ("A", "repeat"));
    }

    #[test]
    fn simbolo_com_shift_vira_digito_fisico() {
        // O GPUI tira o Shift dos símbolos: "!" chega sem modificador.
        let k = to_key_input(&ks("!", Some("!"), Modifiers::none()), false);
        assert_eq!((k.key.as_str(), k.mods.as_str()), ("digit_1", "shift"));
        assert_eq!(k.consumed_mods, "shift");
        assert_eq!(k.unshifted_codepoint, u32::from('1'));
    }

    #[test]
    fn ctrl_alt_e_teclas_nomeadas() {
        let k = to_key_input(&ks("c", None, Modifiers::control()), false);
        assert_eq!(
            (k.key.as_str(), k.mods.as_str(), k.text.as_str()),
            ("key_c", "ctrl", "")
        );
        assert_eq!(k.unshifted_codepoint, u32::from('c'));
        let m = Modifiers {
            control: true,
            alt: true,
            shift: true,
            ..Modifiers::none()
        };
        assert_eq!(
            to_key_input(&ks("up", None, m), false).mods,
            "shift+ctrl+alt"
        );
        assert_eq!(to_key_input(&ks("up", None, m), false).key, "arrow_up");
        assert_eq!(
            to_key_input(&ks("pagedown", None, m), false).key,
            "page_down"
        );
        assert_eq!(to_key_input(&ks("f12", None, m), false).key, "f12");
        assert_eq!(to_key_input(&ks("f99", None, m), false).key, "unidentified");
        assert_eq!(to_key_input(&ks("enter", None, m), false).key, "enter");
        let sp = to_key_input(&ks("space", Some(" "), Modifiers::none()), false);
        assert_eq!((sp.key.as_str(), sp.unshifted_codepoint), ("space", 32));
    }

    #[test]
    fn texto_acentuado_e_atalhos_do_app() {
        let k = to_key_input(&ks("é", Some("é"), Modifiers::none()), false);
        assert_eq!((k.key.as_str(), k.text.as_str()), ("unidentified", "é"));
        assert_eq!(text_input("ção").text, "ção");
        let cs = Modifiers {
            control: true,
            shift: true,
            ..Modifiers::none()
        };
        let map = Keymap::defaults();
        assert_eq!(shortcut(&map, &ks("c", None, cs)), Some(Shortcut::Copy));
        assert_eq!(shortcut(&map, &ks("v", None, cs)), Some(Shortcut::Paste));
        assert_eq!(shortcut(&map, &ks("c", None, Modifiers::control())), None);
        let raw = [("ctrl+shift+c".to_owned(), "none".to_owned())].into();
        let freed = Keymap::from_overrides(&raw);
        assert_eq!(shortcut(&freed, &ks("c", None, cs)), None, "none libera");
    }
}

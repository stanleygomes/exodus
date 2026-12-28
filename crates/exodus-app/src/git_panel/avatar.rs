//! O avatar de quem fez o commit (dono, 2026-12-28): um círculo com as
//! iniciais, na cor de uma das colunas do grafo escolhida pelo nome (a
//! mesma pessoa tem sempre a mesma cor).

use gpui::{AnyElement, IntoElement, ParentElement, SharedString, Styled, div, px};

use super::ui::lane;
use crate::app::theme;

/// As iniciais: primeira letra do primeiro e do último nome
/// (`"Ana Maria Souza"` → `AS`); um nome só, uma letra; sem letra, `?`.
#[must_use]
pub fn initials(name: &str) -> String {
    let words: Vec<&str> = name
        .split(|c: char| c.is_whitespace() || c == '.' || c == '_' || c == '-' || c == '@')
        .filter(|w| w.chars().next().is_some_and(char::is_alphanumeric))
        .collect();
    let first = |w: &&str| {
        w.chars()
            .next()
            .map(|c| c.to_uppercase().collect::<String>())
    };
    match (words.first(), words.get(1..).and_then(<[&str]>::last)) {
        (Some(a), Some(b)) => first(a).unwrap_or_default() + &first(b).unwrap_or_default(),
        (Some(a), None) => first(a).unwrap_or_default(),
        _ => "?".to_owned(),
    }
}

/// A coluna de cor do nome (estável entre execuções).
#[must_use]
pub fn color_of(name: &str) -> usize {
    name.bytes().fold(0usize, |h, b| {
        h.wrapping_mul(31).wrapping_add(usize::from(b))
    })
}

/// O círculo de `side` px.
pub fn avatar(name: &str, side: f32) -> AnyElement {
    div()
        .flex_none()
        .size(px(side))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(lane(color_of(name)))
        .text_color(theme::solid(0xFF_FFFF))
        .text_size(px(side * 0.45))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .child(SharedString::from(initials(name)))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iniciais() {
        assert_eq!(initials("Ana Maria Souza"), "AS");
        assert_eq!(initials("stanley"), "S");
        assert_eq!(initials("john.doe"), "JD");
        assert_eq!(initials("  "), "?");
        assert_eq!(initials("élio"), "É");
        assert_eq!(color_of("ana"), color_of("ana"));
    }
}

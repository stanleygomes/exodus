//! Aparência das notas: estilos do editor e dos campos (sempre opacos) e
//! um botão de texto pequeno.

use gpui::{
    Div, InteractiveElement, MouseButton, ParentElement, SharedString, Stateful, Styled, div, px,
};

use crate::app::theme::color as ui_color;
use crate::app::theme::{ACCENT, CARD_BG, HOVER, TEXT, TEXT_DIM, UI_FONT};
use crate::text_edit::EditorStyle;

/// Fundo opaco dos campos (um tom fora do cartão, segue o tema).
use crate::app::theme::FIELD_BG;
/// Seleção no editor (azul do destaque a 33%).
const SELECTION: u32 = 0x3b82_f655;

/// O editor da nota: mono, opaco (regra do vidro), Tab = 2 espaços.
#[must_use]
pub fn editor(mono: &SharedString) -> EditorStyle {
    EditorStyle {
        font_family: mono.clone(),
        font_size: 13.0,
        line_height: 20.0,
        padding: 12.0,
        background: (CARD_BG << 8) | 0xff,
        text: TEXT,
        caret: ACCENT,
        selection: SELECTION,
        placeholder: Some(t!("notes.placeholder").into()),
        placeholder_color: TEXT_DIM,
        indent: "  ",
        single_line: false,
        code: None,
    }
}

/// Campo de uma linha (busca, renomear) na fonte da interface: o editor
/// mede a linha moldada pela fonte real, então o cursor acompanha o texto
/// proporcional.
#[must_use]
pub fn field(hint: &'static str) -> EditorStyle {
    EditorStyle {
        font_family: UI_FONT.into(),
        font_size: 12.5,
        line_height: 18.0,
        padding: 5.0,
        background: FIELD_BG,
        text: TEXT,
        caret: ACCENT,
        selection: SELECTION,
        placeholder: Some(hint.into()),
        placeholder_color: TEXT_DIM,
        indent: "",
        single_line: true,
        code: None,
    }
}

/// O campo dentro de [`crate::app::chrome::search_pill`]: sem fundo (a
/// pílula pinta) e sem margem do lado (a pílula já tem).
#[must_use]
pub fn search_field(hint: &'static str) -> EditorStyle {
    EditorStyle {
        font_size: 13.0,
        padding: 0.0,
        background: 0,
        ..field(hint)
    }
}

/// Botão de texto pequeno.
pub fn button(id: impl Into<gpui::ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .h(px(24.0))
        .px(px(7.0))
        .rounded(px(6.0))
        .flex()
        .items_center()
        .text_size(px(12.0))
        .text_color(ui_color(TEXT_DIM))
        .hover(|s| s.bg(ui_color(HOVER)).text_color(ui_color(TEXT)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(label.into())
}

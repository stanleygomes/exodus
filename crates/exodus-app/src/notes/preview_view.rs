//! Desenha a prévia (`preview::Block`) com elementos do GPUI: texto com
//! trechos realçados (`StyledText`), links clicáveis (`InteractiveText`
//! → navegador), código num bloco mono e citação com barra à esquerda.

use std::ops::Range;

use gpui::{
    AnyElement, FontStyle, FontWeight, HighlightStyle, InteractiveText, IntoElement, ParentElement,
    SharedString, Styled, StyledText, UnderlineStyle, div, px,
};

use super::markdown::DARK;
use super::preview::{Block, Inline};
use crate::app::theme::color as ui_color;

/// Os blocos, em coluna.
pub fn render(blocks: &[Block], mono: &SharedString) -> AnyElement {
    let mut col = div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .p(px(14.0))
        .text_size(px(13.0));
    for (i, block) in blocks.iter().enumerate() {
        col = col.child(block_element(i, block, mono));
    }
    if blocks.is_empty() {
        col = col.child(
            div()
                .text_color(ui_color(crate::app::theme::TEXT_DIM))
                .child(t!("notes.empty_note")),
        );
    }
    col.into_any_element()
}

fn block_element(i: usize, block: &Block, mono: &SharedString) -> AnyElement {
    match block {
        Block::Heading { level, inlines } => {
            let size = match level {
                1 => 20.0,
                2 => 17.0,
                3 => 15.0,
                _ => 13.5,
            };
            div()
                .pt(px(4.0))
                .text_size(px(size))
                .font_weight(FontWeight::BOLD)
                .child(rich(i, inlines))
                .into_any_element()
        }
        Block::Paragraph(inlines) => div().child(rich(i, inlines)).into_any_element(),
        Block::Item {
            depth,
            marker,
            inlines,
        } => div()
            .flex()
            .flex_row()
            .gap(px(6.0))
            .pl(px(*depth as f32 * 16.0))
            .child(
                div()
                    .flex_none()
                    .min_w(px(14.0))
                    .text_color(ui_color(DARK.list))
                    .child(marker.clone()),
            )
            .child(div().flex_1().min_w_0().child(rich(i, inlines)))
            .into_any_element(),
        Block::Code(code) => div()
            .p(px(8.0))
            .rounded(px(6.0))
            .bg(ui_color(DARK.code_bg))
            .font_family(mono.clone())
            .text_size(px(12.5))
            .text_color(ui_color(DARK.code))
            .child(code.clone())
            .into_any_element(),
        Block::Quote(inlines) => div()
            .pl(px(10.0))
            .border_l_2()
            .border_color(ui_color(DARK.syntax))
            .text_color(ui_color(DARK.quote))
            .italic()
            .child(rich(i, inlines))
            .into_any_element(),
        Block::Rule => div()
            .h(px(1.0))
            .my(px(4.0))
            .bg(ui_color(DARK.syntax))
            .into_any_element(),
    }
}

/// Texto com negrito/itálico/código/link; os links abrem no navegador.
fn rich(i: usize, inlines: &[Inline]) -> AnyElement {
    let mut text = String::new();
    let mut highlights: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
    let mut links: Vec<(Range<usize>, String)> = Vec::new();
    for inline in inlines {
        let start = text.len();
        text.push_str(&inline.text);
        let range = start..text.len();
        if let Some(url) = &inline.link {
            links.push((range.clone(), url.clone()));
        }
        if let Some(style) = highlight(inline) {
            highlights.push((range, style));
        }
    }
    let styled = StyledText::new(text).with_highlights(highlights);
    if links.is_empty() {
        return styled.into_any_element();
    }
    let ranges = links.iter().map(|(r, _)| r.clone()).collect();
    let urls: Vec<String> = links.into_iter().map(|(_, u)| u).collect();
    InteractiveText::new(("preview-text", i), styled)
        // no-pointer: InteractiveText already shows the hand over links.
        .on_click(ranges, move |n, _, cx| {
            if let Some(url) = urls.get(n) {
                cx.open_url(url);
            }
        })
        .into_any_element()
}

fn highlight(inline: &Inline) -> Option<HighlightStyle> {
    if !(inline.bold || inline.italic || inline.code || inline.link.is_some()) {
        return None;
    }
    let mut style = HighlightStyle::default();
    if inline.bold {
        style.font_weight = Some(FontWeight::BOLD);
    }
    if inline.italic {
        style.font_style = Some(FontStyle::Italic);
    }
    if inline.code {
        style.color = Some(ui_color(DARK.code));
        style.background_color = Some(ui_color(DARK.code_bg));
    }
    if inline.link.is_some() {
        let color = ui_color(DARK.link);
        style.color = Some(color);
        style.underline = Some(UnderlineStyle {
            color: Some(color),
            thickness: px(1.0),
            wavy: false,
        });
    }
    Some(style)
}

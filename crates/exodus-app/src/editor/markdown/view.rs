//! O desenho da prévia de Markdown: coluna de leitura centrada, títulos
//! com peso, código em fonte mono num fundo de leve, citação com barra à
//! esquerda e links na cor de destaque (clicáveis), no jeito do Quick
//! Look do macOS.

use gpui::{
    AnyElement, FontStyle, FontWeight, HighlightStyle, InteractiveElement, InteractiveText,
    IntoElement, ParentElement, SharedString, StatefulInteractiveElement, StrikethroughStyle,
    Styled, StyledText, UnderlineStyle, div, prelude::FluentBuilder, px,
};

use super::parse::{Block, Inline, Mark};
use crate::app::theme::{self, ACCENT, BORDER, GROUP_BG, TEXT, TEXT_DIM};

/// Largura máxima da coluna de texto.
const COLUMN: f32 = 760.0;

/// A prévia inteira (rola sozinha).
pub fn preview(blocks: &[Block], mono: &SharedString) -> AnyElement {
    // Itens seguidos da lista e linhas da tabela ficam juntos; o resto
    // ganha um respiro entre blocos.
    let items = blocks.iter().enumerate().map(|(i, b)| {
        let tight = i > 0 && same_run(&blocks[i - 1], b);
        div()
            .mt(px(if i == 0 || tight { 0.0 } else { 10.0 }))
            .child(block(i, b, mono))
    });
    div()
        .id("md-preview")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .child(
            div()
                .max_w(px(COLUMN))
                .mx_auto()
                .px(px(28.0))
                .py(px(22.0))
                .flex()
                .flex_col()
                .text_size(px(14.0))
                .line_height(px(22.0))
                .text_color(theme::color(TEXT))
                .children(items),
        )
        .into_any_element()
}

fn same_run(prev: &Block, b: &Block) -> bool {
    matches!(
        (prev, b),
        (Block::Item { .. }, Block::Item { .. }) | (Block::Row { .. }, Block::Row { .. })
    )
}

fn block(i: usize, b: &Block, mono: &SharedString) -> AnyElement {
    match b {
        Block::Heading(level, text) => heading(i, *level, text),
        Block::Para { text, quote } => div()
            .when(*quote, |d| {
                d.pl(px(12.0))
                    .border_l(px(3.0))
                    .border_color(theme::color(BORDER))
                    .text_color(theme::color(TEXT_DIM))
            })
            .child(rich(i, text))
            .into_any_element(),
        Block::Item {
            depth,
            marker,
            text,
        } => div()
            .flex()
            .py(px(1.0))
            .pl(px(*depth as f32 * 20.0))
            .child(
                div()
                    .flex_none()
                    .w(px(22.0))
                    .text_color(theme::color(TEXT_DIM))
                    .child(SharedString::from(marker.clone())),
            )
            .child(div().flex_1().min_w_0().child(rich(i, text)))
            .into_any_element(),
        Block::Code(code) => div()
            .p(px(12.0))
            .rounded(px(6.0))
            .bg(theme::color(GROUP_BG))
            .font_family(mono.clone())
            .text_size(px(12.5))
            .line_height(px(19.0))
            .child(SharedString::from(code.clone()))
            .into_any_element(),
        Block::Rule => div()
            .my(px(6.0))
            .h(px(1.0))
            .bg(theme::color(BORDER))
            .into_any_element(),
        Block::Row { cells, head } => row(i, cells, *head),
    }
}

fn heading(i: usize, level: u8, text: &Inline) -> AnyElement {
    let size = match level {
        1 => 26.0,
        2 => 21.0,
        3 => 17.0,
        _ => 15.0,
    };
    div()
        .mt(px(if level <= 2 { 10.0 } else { 6.0 }))
        .text_size(px(size))
        .line_height(px(size * 1.3))
        .font_weight(FontWeight::SEMIBOLD)
        .when(level <= 2, |d| {
            d.pb(px(6.0))
                .border_b_1()
                .border_color(theme::color(BORDER))
        })
        .child(rich(i, text))
        .into_any_element()
}

fn row(i: usize, cells: &[Inline], head: bool) -> AnyElement {
    div()
        .flex()
        .border_b_1()
        .border_color(theme::color(BORDER))
        .when(head, |d| d.font_weight(FontWeight::SEMIBOLD))
        .children(cells.iter().enumerate().map(|(j, c)| {
            div()
                .flex_1()
                .min_w_0()
                .px(px(8.0))
                .py(px(4.0))
                .child(rich(i * 64 + j, c))
        }))
        .into_any_element()
}

/// O texto com as marcas; os links abrem no navegador.
fn rich(id: usize, text: &Inline) -> AnyElement {
    let highlights: Vec<_> = text
        .marks
        .iter()
        .map(|(r, m)| (r.clone(), style(*m)))
        .collect();
    let styled = StyledText::new(SharedString::from(text.text.clone())).with_highlights(highlights);
    if text.links.is_empty() {
        return styled.into_any_element();
    }
    let ranges = text.links.iter().map(|(r, _)| r.clone()).collect();
    let urls: Vec<String> = text.links.iter().map(|(_, u)| u.clone()).collect();
    InteractiveText::new(("md-text", id), styled)
        // no-pointer: o InteractiveText põe a mãozinha sobre os links.
        .on_click(ranges, move |n, _, cx| {
            if let Some(url) = urls.get(n) {
                cx.open_url(url);
            }
        })
        .into_any_element()
}

fn style(mark: Mark) -> HighlightStyle {
    match mark {
        Mark::Bold => HighlightStyle {
            font_weight: Some(FontWeight::BOLD),
            ..HighlightStyle::default()
        },
        Mark::Italic => HighlightStyle {
            font_style: Some(FontStyle::Italic),
            ..HighlightStyle::default()
        },
        Mark::Code => HighlightStyle {
            background_color: Some(theme::color(GROUP_BG)),
            color: Some(theme::color(TEXT)),
            ..HighlightStyle::default()
        },
        Mark::Strike => HighlightStyle {
            strikethrough: Some(StrikethroughStyle {
                thickness: px(1.0),
                color: None,
            }),
            ..HighlightStyle::default()
        },
        Mark::Link => HighlightStyle {
            color: Some(theme::color(ACCENT)),
            underline: Some(UnderlineStyle {
                thickness: px(1.0),
                color: None,
                wavy: false,
            }),
            ..HighlightStyle::default()
        },
    }
}

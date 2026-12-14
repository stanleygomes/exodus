//! Peças da janela de Configurações (DESIGN.md: cartões agrupados estilo
//! iOS): cartão, linha, controle segmentado, chave liga/desliga e −/+.
//! Os cliques chegam prontos (`cx.listener`) de quem monta a página.

use crate::press::Press;
use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, InteractiveElement, IntoElement, ParentElement,
    SharedString, Styled, Window, div, prelude::FluentBuilder, px,
};

use crate::app::theme::{self, ACCENT, BORDER, DIVIDER, GROUP_BG, HOVER, SELECTED, TEXT_DIM};

/// Uma opção de lista de escolha única, como nos Ajustes do iOS: nome
/// (e um detalhe apagado embaixo) à esquerda, ✓ no destaque na escolhida;
/// a linha inteira é o clique. Vão num [`card`], uma por linha.
pub fn choice(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    detail: Option<String>,
    on: bool,
    click: OnClick,
) -> AnyElement {
    div()
        .id(id)
        .min_h(px(44.0))
        .px(px(12.0))
        .py(px(6.0))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .rounded(px(theme::CARD_RADIUS))
        .hover(|s| s.bg(theme::color(HOVER)))
        .on_press(click)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(label.into())
                .children(detail.map(|d| dim(d).text_size(px(11.5)))),
        )
        .child(
            gpui::svg()
                .data(crate::app::chrome::icon::CHECK)
                .flex_none()
                .size(px(16.0))
                .text_color(if on {
                    theme::color(ACCENT)
                } else {
                    gpui::transparent_black()
                }),
        )
        .into_any_element()
}

/// Um clique já ligado à janela.
pub type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// Título de um grupo de cartões.
pub fn section(title: impl Into<SharedString>) -> Div {
    div()
        .pt(px(14.0))
        .pb(px(6.0))
        .px(px(4.0))
        .text_size(px(11.0))
        .text_color(theme::color(TEXT_DIM))
        .child(title.into())
}

/// Cartão com as linhas separadas por um fio.
pub fn card(rows: Vec<AnyElement>) -> Div {
    let n = rows.len();
    let mut out = div()
        .flex()
        .flex_col()
        .rounded(px(theme::CARD_RADIUS))
        .bg(theme::color(GROUP_BG))
        .border_1()
        .border_color(theme::color(BORDER));
    for (i, row) in rows.into_iter().enumerate() {
        out = out.child(row);
        if i + 1 < n {
            out = out.child(div().mx(px(12.0)).h(px(1.0)).bg(theme::color(DIVIDER)));
        }
    }
    out
}

/// Linha: rótulo (e dica) à esquerda, controle à direita.
pub fn row(
    label: impl Into<SharedString>,
    hint: Option<String>,
    control: AnyElement,
) -> AnyElement {
    // O rótulo nunca some espremido pelo controle (o nome do host virava
    // uma letra por linha ao lado de um status longo).
    let text = div()
        .flex_1()
        .min_w(px(LABEL_MIN))
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(label.into())
        .children(hint.map(|h| {
            div()
                .text_size(px(11.0))
                .text_color(theme::color(TEXT_DIM))
                .child(h)
        }));
    div()
        .min_h(px(40.0))
        .px(px(12.0))
        .py(px(6.0))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(12.0))
        .child(text)
        .child(div().flex_shrink_1().min_w_0().child(control))
        .into_any_element()
}

/// Largura mínima do rótulo de uma linha.
const LABEL_MIN: f32 = 140.0;

/// Controle segmentado: uma opção por botão, a escolhida em destaque.
pub fn segmented(id: &'static str, options: Vec<(&'static str, bool, OnClick)>) -> AnyElement {
    let mut bar = div()
        .flex()
        .flex_row()
        .p(px(2.0))
        .gap(px(2.0))
        .rounded(px(7.0))
        .bg(theme::color(0x0000_0040));
    for (i, (label, on, click)) in options.into_iter().enumerate() {
        bar = bar.child(
            div()
                .id(ElementId::NamedInteger(id.into(), i as u64))
                .px(px(10.0))
                .h(px(24.0))
                .flex()
                .items_center()
                .rounded(px(5.0))
                .text_size(px(12.0))
                .when(on, |d| d.bg(theme::color(SELECTED)))
                .when(!on, |d| {
                    d.text_color(theme::color(TEXT_DIM))
                        .hover(|s| s.bg(theme::color(HOVER)))
                })
                .on_press(click)
                .child(label),
        );
    }
    bar.into_any_element()
}

/// Chave liga/desliga.
pub fn toggle(id: impl Into<ElementId>, on: bool, click: OnClick) -> AnyElement {
    let knob = div()
        .size(px(16.0))
        .rounded_full()
        .bg(theme::color(0xffff_ffff));
    div()
        .id(id)
        .w(px(34.0))
        .h(px(20.0))
        .p(px(2.0))
        .rounded_full()
        .flex()
        .flex_row()
        .when(on, |d| d.bg(theme::color(ACCENT)).justify_end())
        .when(!on, |d| d.bg(theme::color(0xffff_ff26)))
        .on_press(click)
        .child(knob)
        .into_any_element()
}

/// −/+ com o valor no meio.
pub fn stepper(id: &'static str, value: String, minus: OnClick, plus: OnClick) -> AnyElement {
    let button = |n: u64, glyph: &'static str, click: OnClick| {
        div()
            .id(ElementId::NamedInteger(id.into(), n))
            .size(px(24.0))
            .rounded(px(6.0))
            .flex()
            .items_center()
            .justify_center()
            .bg(theme::color(0xffff_ff10))
            .hover(|s| s.bg(theme::color(0xffff_ff24)))
            .on_press(click)
            .child(glyph)
    };
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(button(0, "−", minus))
        .child(div().min_w(px(44.0)).flex().justify_center().child(value))
        .child(button(1, "+", plus))
        .into_any_element()
}

/// Botão de texto pequeno.
pub fn small_button(id: impl Into<ElementId>, label: &'static str, click: OnClick) -> AnyElement {
    button_base(id, label)
        .text_color(theme::color(theme::TEXT))
        .bg(theme::color(0xffff_ff12))
        .hover(|s| s.bg(theme::color(0xffff_ff1f)))
        .on_press(click)
        .into_any_element()
}

/// Botão principal (azul): a ação que conclui a tela, como "Aplicar".
pub fn primary_button(id: impl Into<ElementId>, label: &'static str, click: OnClick) -> AnyElement {
    button_base(id, label)
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(gpui::white())
        .bg(theme::color(theme::ACCENT))
        .hover(|s| s.bg(theme::color(0x2563_ebff)))
        .on_press(click)
        .into_any_element()
}

fn button_base(id: impl Into<ElementId>, label: &'static str) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .px(px(10.0))
        .h(px(24.0))
        .flex()
        .items_center()
        .rounded(px(6.0))
        .text_size(px(12.0))
        .child(label)
}

/// Texto secundário.
pub fn dim(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(12.0))
        .text_color(theme::color(TEXT_DIM))
        .child(text.into())
}

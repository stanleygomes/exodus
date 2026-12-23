//! Peças da janela de Configurações (DESIGN.md: cartões agrupados estilo
//! iOS): cartão, linha, lista com ✓, bolinha de seleção e chave.
//! Os cliques chegam prontos (`cx.listener`) de quem monta a página.

use crate::press::Press;
use gpui::AnimationExt as _;
use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, InteractiveElement, IntoElement, ParentElement,
    SharedString, SpringAnimation, Styled, Window, div, px,
};

use crate::app::theme::{self, ACCENT, BORDER, DIVIDER, GROUP_BG, HOVER, TEXT_DIM};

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

/// Nota embaixo de um cartão (como o texto cinza sob os grupos do iOS).
pub fn footnote(text: impl Into<SharedString>) -> Div {
    div()
        .pt(px(6.0))
        .px(px(12.0))
        .text_size(px(11.5))
        .text_color(theme::color(TEXT_DIM))
        .child(text.into())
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

/// Bolinha de seleção, como embaixo das miniaturas do iOS: anel vazio;
/// escolhida, cheia no destaque com ✓ branco.
pub fn radio(on: bool) -> Div {
    let base = div()
        .flex_none()
        .size(px(20.0))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center();
    if on {
        base.bg(theme::color(ACCENT)).child(
            gpui::svg()
                .data(crate::app::chrome::icon::CHECK)
                .size(px(13.0))
                .text_color(gpui::white()),
        )
    } else {
        base.border_2().border_color(theme::color(0xffff_ff4d))
    }
}

/// Chave liga/desliga. A bolinha corre com mola e o fundo passa do cinza
/// ao verde junto (DESIGN.md "Movimento").
pub fn toggle(id: impl Into<ElementId>, on: bool, click: OnClick) -> AnyElement {
    let id: ElementId = id.into();
    // Em RGB: em HSL o matiz giraria (azul → roxo → cinza) no caminho.
    let off_bg = gpui::Rgba::from(theme::color(0xffff_ff26));
    let on_bg = gpui::Rgba::from(theme::color(theme::ACCENT));
    div()
        .id(id.clone())
        .w(px(34.0))
        .h(px(20.0))
        .p(px(2.0))
        .rounded_full()
        .flex()
        .flex_row()
        .on_press(click)
        .with_spring(
            ElementId::NamedChild(std::sync::Arc::new(id), "knob".into()),
            SpringAnimation::new(crate::motion::SNAPPY).to(on),
            move |d, phase| {
                // Verde do iOS ligado (dono, 2026-12-14: "cara de iOS").
                let p = phase.clamp(0.0..=1.0);
                d.bg(p.interpolate(off_bg, on_bg)).child(
                    div()
                        .size(px(16.0))
                        .ml(px(KNOB_TRAVEL * phase.0))
                        .rounded_full()
                        .bg(theme::color(0xffff_ffff)),
                )
            },
        )
        .into_any_element()
}

/// Quanto a bolinha da chave anda (34 − 2×2 de margem − 16).
const KNOB_TRAVEL: f32 = 14.0;

/// Botão de texto pequeno.
pub fn small_button(id: impl Into<ElementId>, label: &'static str, click: OnClick) -> AnyElement {
    button_base(id, label)
        .text_color(theme::color(theme::TEXT))
        .bg(theme::color(0xffff_ff12))
        .hover(|s| s.bg(theme::color(0xffff_ff1f)))
        .on_press(click)
        .into_any_element()
}

/// Botão principal (no destaque do tema): a ação que conclui a tela, como "Aplicar".
pub fn primary_button(id: impl Into<ElementId>, label: &'static str, click: OnClick) -> AnyElement {
    button_base(id, label)
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(gpui::white())
        .bg(theme::color(theme::ACCENT))
        .hover(|s| s.bg(theme::color(theme::ACCENT_HOVER)))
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

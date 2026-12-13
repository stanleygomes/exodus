//! O ícone da aba (DESIGN.md "Os ícones"): quadrado arredondado na cor
//! da marca com acabamento de ícone de app do macOS (gradiente vertical
//! sutil, mais claro em cima, e borda de 1 px mais clara), como o `>_` do
//! Rex. Aba com splits ganha o ícone empilhado: o painel focado na
//! frente e, atrás (deslocados para cima e para a direita), cartões com
//! os outros painéis.

use exodus_core::detect::Detection;
use gpui::{
    AnyElement, Div, FontWeight, IntoElement, ParentElement, Styled, div, linear_color_stop,
    linear_gradient, prelude::FluentBuilder, px, rgb, svg,
};

use super::chrome::icon::PROMPT;
use super::theme::{self, ACCENT};
use crate::workspace::Tab;
use crate::workspace::icons::{Glyph, badge_color, glyph};

/// Lado do ícone na lateral.
const SIDE: f32 = 22.0;
/// Verde do `>_` (DESIGN.md).
const PROMPT_GREEN: u32 = 0x4ADE80;
/// Quantos cartões atrás, no máximo.
const MAX_BEHIND: usize = 2;
/// Deslocamento de cada cartão de trás (para cima e para a direita).
const STACK_STEP: f32 = 3.0;
/// Lado do ponto de aviso (bell), com o anel de 2 px.
const DOT: f32 = 10.0;

/// Mistura `rgb` com branco (`amount` > 0) ou preto (< 0).
#[must_use]
pub fn shade(rgb: u32, amount: f32) -> u32 {
    let (target, k) = if amount >= 0.0 {
        (255.0, amount.min(1.0))
    } else {
        (0.0, (-amount).min(1.0))
    };
    let mix = |shift: u32| {
        let c = ((rgb >> shift) & 0xFF) as f32;
        ((c + (target - c) * k).round() as u32).min(255) << shift
    };
    mix(16) | mix(8) | mix(0)
}

/// O quadrado de fundo: gradiente de cima (mais claro) para baixo e borda
/// de 1 px mais clara que a cor.
fn tile(bg: u32, side: f32) -> Div {
    div()
        .flex_none()
        .size(px(side))
        .rounded(px((side * 0.27).round()))
        .bg(linear_gradient(
            180.0,
            linear_color_stop(rgb(shade(bg, 0.10)), 0.0),
            linear_color_stop(rgb(shade(bg, -0.08)), 1.0),
        ))
        .border_1()
        .border_color(rgb(shade(bg, 0.22)))
        .flex()
        .items_center()
        .justify_center()
}

fn mark(icon: &str, g: &Glyph, side: f32) -> AnyElement {
    let bytes = if icon == "terminal" {
        Some(PROMPT)
    } else {
        crate::icons::svg(icon)
    };
    let color = if icon == "terminal" {
        PROMPT_GREEN
    } else {
        g.fg
    };
    match bytes {
        Some(bytes) => svg()
            .data(bytes)
            .size(px((side * 0.6).round()))
            .text_color(rgb(color))
            .into_any_element(),
        None => div()
            .text_size(px((side * 0.45).round()))
            .font_weight(FontWeight::BOLD)
            .text_color(rgb(color))
            .child(g.text.clone())
            .into_any_element(),
    }
}

/// [`tab_badge`] de um ícone só, com o lado `side` em px.
pub(super) fn sized_badge(d: &Detection, dot: bool, side: f32) -> AnyElement {
    let g = glyph(d.icon, badge_color(d.icon, d.color, theme::is_light()));
    tile(g.bg, side)
        .relative()
        .child(mark(d.icon, &g, side))
        .when(dot, |d| {
            d.child(
                // No canto de cima à direita, com um anel na cor da lateral
                // para não se misturar com o ícone nem com a pilha.
                div()
                    .absolute()
                    .top(px(-DOT / 2.0 + 1.0))
                    .right(px(-DOT / 2.0 + 1.0))
                    .size(px(DOT))
                    .rounded_full()
                    .border_2()
                    .border_color(theme::solid(theme::WINDOW_BG))
                    .bg(theme::color(ACCENT)),
            )
        })
        .into_any_element()
}

/// Um cartão de trás: só o quadrado na cor do painel (a borda de cima
/// aparece acima do ícone da frente).
fn behind(d: &Detection, side: f32) -> Div {
    let g = glyph(d.icon, badge_color(d.icon, d.color, theme::is_light()));
    // Um pouco mais escuro que a cor: dois painéis da mesma marca (dois
    // Claude Code) ainda se leem como pilha.
    tile(shade(g.bg, -0.22), side)
}

/// O ícone da linha da aba: um só, ou empilhado quando a janela tem
/// splits (o focado na frente, até dois cartões atrás).
pub(super) fn tab_badge(tab: &Tab) -> AnyElement {
    if tab.panes.is_empty() {
        return sized_badge(&tab.detection, tab.unseen, SIDE);
    }
    let n = tab.panes.len().min(MAX_BEHIND);
    // De trás para a frente: o mais fundo é o menor e o mais alto.
    // De trás para a frente: cada cartão do mesmo tamanho, deslocado para
    // cima e para a direita. Só para cima, a borda de 4 px que sobrava
    // era mais fina que o canto arredondado e virava um risco solto.
    let cards = (0..n).rev().map(|i| {
        let step = STACK_STEP * (i + 1) as f32;
        div()
            .absolute()
            .top(px(-step))
            .left(px(step))
            .child(behind(&tab.panes[i].detection, SIDE))
    });
    div()
        .relative()
        .flex_none()
        .size(px(SIDE))
        .children(cards)
        .child(div().absolute().top_0().left_0().child(sized_badge(
            &tab.detection,
            tab.unseen,
            SIDE,
        )))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::shade;

    #[test]
    fn clareia_e_escurece() {
        assert_eq!(shade(0x000000, 0.5), 0x808080);
        assert_eq!(shade(0xFFFFFF, -1.0), 0x000000);
        assert_eq!(shade(0x204060, 0.0), 0x204060);
    }
}

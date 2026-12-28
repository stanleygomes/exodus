//! O ícone da aba (DESIGN.md "Os ícones"): retângulo arredondado na cor
//! da marca com acabamento de ícone de app do macOS (gradiente vertical
//! sutil, mais claro em cima, e borda de 1 px mais clara), como o `>_` do
//! Rex. Aba com splits ganha o ícone empilhado: o painel focado na
//! frente e, atrás (menores e subindo reto), cartões com os outros
//! painéis.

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
/// Quanto cada cartão de trás sobe acima do da frente.
const STACK_STEP: f32 = 3.0;
/// Quanto cada cartão de trás encolhe, em fração do lado.
const STACK_SHRINK: f32 = 0.14;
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

/// Raio dos cantos em fração da altura (squircle do iOS, ~22%).
const CORNER: f32 = 0.22;
/// Largura do ícone em relação à altura (dono, 2026-12-14: retângulo um
/// pouco mais largo que alto, não quadrado).
const ASPECT: f32 = 1.3;

/// Largura do ícone de altura `side`.
pub(super) fn width_of(side: f32) -> f32 {
    (side * ASPECT).round()
}

/// O retângulo de fundo: gradiente de cima (mais claro) para baixo e
/// borda de 1 px mais clara que a cor. Tamanho travado (mínimo e máximo
/// iguais): nunca estica nem encolhe num flex.
fn tile(bg: u32, side: f32) -> Div {
    let side = side.round();
    let w = width_of(side);
    div()
        .flex_none()
        .w(px(w))
        .h(px(side))
        .min_w(px(w))
        .max_w(px(w))
        .min_h(px(side))
        .max_h(px(side))
        .rounded(px((side * CORNER).round()))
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

fn mark(icon: &str, g: &Glyph, side: f32, mono: bool) -> AnyElement {
    let bytes = if icon == "terminal" {
        Some(PROMPT)
    } else {
        crate::icons::svg(icon)
    };
    let color = if icon == "terminal" && !mono {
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

/// Cinza do ícone apagado (aba inativa na barra): fundo e marca.
fn mono_colors() -> (u32, u32) {
    if theme::is_light() {
        (0xC9CCD1, 0x6B7280)
    } else {
        (0x3F434A, 0xA1A6AE)
    }
}

/// O desenho do ícone: as cores da marca ou, `mono`, o cinza.
fn look(d: &Detection, mono: bool) -> Glyph {
    let mut g = glyph(d.icon, badge_color(d.icon, d.color, theme::is_light()));
    if mono {
        (g.bg, g.fg) = mono_colors();
    }
    g
}

/// [`tab_badge`] de um ícone só, com o lado `side` em px.
pub(super) fn sized_badge(d: &Detection, dot: bool, side: f32) -> AnyElement {
    badge(d, dot, side, false)
}

/// Um ícone só: lado `side`, ponto de aviso (`dot`) e, `mono`, cinza.
fn badge(d: &Detection, dot: bool, side: f32, mono: bool) -> AnyElement {
    let g = look(d, mono);
    // A bolinha vai por fora do quadrado: filha dele, a borda arredondada
    // era pintada por cima dela (dono, 2026-12-28).
    div()
        .relative()
        .flex_none()
        .child(tile(g.bg, side).child(mark(d.icon, &g, side, mono)))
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
fn behind(d: &Detection, side: f32, mono: bool) -> Div {
    let g = look(d, mono);
    // Um pouco mais escuro que a cor: dois painéis da mesma marca (dois
    // Claude Code) ainda se leem como pilha.
    tile(shade(g.bg, -0.22), side)
}

/// A aba pede atenção: sino não visto, ou o agente parado esperando,
/// com erro ou terminado sem ter sido visto (a bolinha do ícone).
fn wants_you(tab: &Tab) -> bool {
    use crate::workspace::AgentState;
    tab.unseen
        || matches!(
            tab.agent,
            Some(AgentState::Blocked | AgentState::Error | AgentState::Done)
        )
}

/// O ícone da linha da aba: um só, ou empilhado quando a janela tem
/// splits (o focado na frente, até dois cartões atrás).
pub(super) fn tab_badge(tab: &Tab) -> AnyElement {
    tab_badge_with(tab, SIDE, false)
}

/// [`tab_badge`] com o lado `side` e, `mono`, cinza (aba inativa na
/// barra de abas).
pub(super) fn tab_badge_with(tab: &Tab, side: f32, mono: bool) -> AnyElement {
    if tab.panes.is_empty() {
        return badge(&tab.detection, wants_you(tab), side, mono);
    }
    let n = tab.panes.len().min(MAX_BEHIND);
    let w = width_of(side.round());
    // De trás para a frente, como a pilha do app do Claude (dono,
    // 2026-12-18): cada cartão de trás um pouco menor, centrado e subindo
    // reto, então a beira de cima mostra os cantos arredondados inteiros.
    // A pilha toda fica centrada na caixa de um ícone (dono, 2026-12-16):
    // o da frente desce metade da subida total.
    let half = STACK_STEP * n as f32 / 2.0;
    let cards = (0..n).rev().map(|i| {
        let level = (i + 1) as f32;
        let small = (side * (1.0 - STACK_SHRINK * level)).round();
        div()
            .absolute()
            .top(px(half - STACK_STEP * level))
            .left(px((w - width_of(small)) / 2.0))
            .child(behind(&tab.panes[i].detection, small, mono))
    });
    div()
        .relative()
        .flex_none()
        .w(px(w))
        .h(px(side.round()))
        .children(cards)
        .child(div().absolute().top(px(half)).left_0().child(badge(
            &tab.detection,
            wants_you(tab),
            side,
            mono,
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

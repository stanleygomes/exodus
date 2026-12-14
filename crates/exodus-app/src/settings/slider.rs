//! Slider de passos, como o Tamanho do Texto do iOS (dono, 2026-12-14):
//! `A` pequeno, trilho com um ponto por passo e a bolinha, `A` grande.
//! Clicar num ponto do trilho ou arrastar por cima escolhe o passo.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ElementId, InteractiveElement, IntoElement, MouseButton, ParentElement,
    SharedString, Styled, Window, div, px, relative,
};

use crate::app::theme::{self, TEXT_DIM};

/// Escolhe o passo `i` (0 = o menor).
pub type Pick = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// Largura da bolinha.
const KNOB_W: f32 = 26.0;
/// Altura da área do trilho.
const TRACK_H: f32 = 28.0;

/// `steps` passos (≥ 2), o `at` escolhido; `small`/`big` nas pontas.
pub fn slider(
    id: &'static str,
    (steps, at): (usize, usize),
    (small, big): (SharedString, SharedString),
    pick: Pick,
) -> AnyElement {
    let steps = steps.max(2);
    let at = at.min(steps - 1);
    #[allow(clippy::cast_precision_loss)]
    let frac = at as f32 / (steps - 1) as f32;
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(12.0))
        .child(end(small, 12.0))
        .child(track(id, steps, at, frac, pick))
        .child(end(big, 19.0))
        .into_any_element()
}

fn end(text: SharedString, size: f32) -> impl IntoElement {
    div()
        .flex_none()
        .text_size(px(size))
        .text_color(theme::color(TEXT_DIM))
        .child(text)
}

fn track(id: &'static str, steps: usize, at: usize, frac: f32, pick: Pick) -> impl IntoElement {
    let line = |from: f32, to: f32, color: u32| {
        div()
            .absolute()
            .top(px(TRACK_H / 2.0 - 2.0))
            .left(relative(from))
            .w(relative(to - from))
            .h(px(4.0))
            .rounded_full()
            .bg(theme::color(color))
    };
    // Os pontos, um por passo, logo abaixo do trilho.
    let dots = div()
        .absolute()
        .top(px(TRACK_H / 2.0 + 6.0))
        .left_0()
        .right_0()
        .flex()
        .flex_row()
        .justify_between()
        .children((0..steps).map(|_| {
            div()
                .size(px(3.0))
                .rounded_full()
                .bg(theme::color(0xffff_ff40))
        }));
    let knob = div()
        .absolute()
        .top(px(TRACK_H / 2.0 - 10.0))
        .left(relative(frac))
        .ml(px(-KNOB_W / 2.0))
        .w(px(KNOB_W))
        .h(px(20.0))
        .rounded_full()
        .bg(gpui::white())
        .shadow(vec![gpui::BoxShadow {
            color: gpui::hsla(0.0, 0.0, 0.0, 0.3),
            offset: gpui::point(px(0.0), px(1.0)),
            blur_radius: px(4.0),
            spread_radius: px(0.0),
            inset: false,
        }]);
    // Uma faixa de toque por passo, por cima de tudo.
    let hits = div()
        .absolute()
        .top_0()
        .bottom_0()
        .left(px(-KNOB_W / 2.0))
        .right(px(-KNOB_W / 2.0))
        .flex()
        .flex_row()
        .children((0..steps).map(|i| hit(id, i, at, pick.clone())));
    div()
        .flex_1()
        .min_w(px(120.0))
        .h(px(TRACK_H))
        .mx(px(KNOB_W / 2.0))
        .relative()
        .child(line(0.0, 1.0, 0xffff_ff26))
        .child(line(0.0, frac, 0xffff_ffb3))
        .child(dots)
        .child(knob)
        .child(hits)
}

fn hit(id: &'static str, i: usize, at: usize, pick: Pick) -> impl IntoElement {
    let on_down = pick.clone();
    div()
        .id(ElementId::NamedInteger(id.into(), i as u64))
        .flex_1()
        .h_full()
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            on_down(i, window, cx);
        })
        // Arrastar com o botão apertado passa pelos passos.
        .on_mouse_move(move |e, window, cx| {
            if e.pressed_button == Some(MouseButton::Left) && i != at {
                pick(i, window, cx);
            }
        })
}

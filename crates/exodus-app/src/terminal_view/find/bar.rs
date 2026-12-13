//! A barra de busca: flutuante no topo do cartão, com o mesmo vidro
//! desenhado dos outros flutuantes (tokens de `app::theme`, DESIGN.md
//! § Vidro: 90 % de tinta, borda 1 px branca 8 %, brilho de topo 12 %,
//! sombra blur 20 px a 22 %). O campo de texto é 100 % opaco, no fundo do
//! tema do terminal.

use crate::press::Press;
use gpui::{
    AnyElement, BoxShadow, Context, Hsla, InteractiveElement, IntoElement, MouseButton,
    ParentElement, SharedString, Styled, div, point, px,
};

use super::super::TerminalView;
use super::state::FindState;
use crate::app::theme;

const RADIUS: f32 = theme::PILL_RADIUS;
const WIDTH: f32 = 380.0;

/// Cores da barra.
#[derive(Clone, Copy)]
struct Colors {
    /// Fundo do terminal (o campo).
    bg: Hsla,
    /// Texto.
    fg: Hsla,
}

impl Colors {
    fn glass() -> gpui::Rgba {
        theme::with_alpha(theme::FLOAT_TINT, theme::FLOAT_OPACITY)
    }

    fn field(self) -> Hsla {
        Hsla { a: 1.0, ..self.bg }
    }

    fn dim(self) -> Hsla {
        Hsla { a: 0.6, ..self.fg }
    }
}

impl TerminalView {
    /// A barra, se aberta.
    pub(in super::super) fn find_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.find.state();
        if !state.is_open() {
            return None;
        }
        let colors = Colors {
            bg: self.cache.background(),
            fg: theme::color(theme::TEXT),
        };
        Some(
            div()
                .id("find-bar")
                .absolute()
                .top(px(8.0))
                .right(px(16.0))
                .w(px(WIDTH))
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .p(px(6.0))
                .rounded(px(RADIUS))
                .bg(Colors::glass())
                .border_1()
                .border_color(theme::color(theme::FLOAT_BORDER))
                .shadow(vec![BoxShadow {
                    color: gpui::hsla(0.0, 0.0, 0.0, theme::FLOAT_SHADOW_ALPHA),
                    offset: point(px(0.0), px(4.0)),
                    blur_radius: px(theme::FLOAT_SHADOW_BLUR),
                    spread_radius: px(0.0),
                    inset: false,
                }])
                .text_size(px(12.5))
                .text_color(colors.fg)
                .child(shine())
                .child(field(state, colors))
                .child(div().text_color(colors.dim()).child(state.counter()))
                .child(case_button(state, colors, cx))
                .child(button("find-next", "↑", cx, |v, cx| {
                    v.find_go(FindState::older, cx)
                }))
                .child(button("find-prev", "↓", cx, |v, cx| {
                    v.find_go(FindState::newer, cx)
                }))
                .child(button("find-close", "×", cx, Self::close_find))
                .into_any_element(),
        )
    }
}

/// Brilho fino no topo (1 px), por dentro dos cantos arredondados.
fn shine() -> impl IntoElement {
    div()
        .absolute()
        .top(px(0.0))
        .left(px(RADIUS))
        .right(px(RADIUS))
        .h(px(1.0))
        .bg(theme::color(theme::FLOAT_SHINE))
}

fn field(state: &FindState, colors: Colors) -> impl IntoElement {
    let text: SharedString = if state.query().is_empty() {
        t!("terminal.find.placeholder").into()
    } else {
        state.query().to_owned().into()
    };
    let color = if state.query().is_empty() {
        colors.dim()
    } else {
        colors.fg
    };
    div()
        .flex_1()
        .flex()
        .flex_row()
        .items_center()
        .overflow_hidden()
        .h(px(24.0))
        .px(px(8.0))
        .rounded(px(5.0))
        .bg(colors.field())
        .border_1()
        .border_color(theme::color(theme::FLOAT_BORDER))
        .child(div().truncate().text_color(color).child(text))
        // Cursor do campo (o texto sempre entra no fim).
        .child(div().w(px(1.0)).h(px(14.0)).bg(colors.fg))
}

fn case_button(state: &FindState, colors: Colors, cx: &mut Context<TerminalView>) -> AnyElement {
    let b = button("find-case", "Aa", cx, |v, cx| {
        v.find_edit(
            |s| {
                s.toggle_case();
                true
            },
            cx,
        );
    });
    if state.case_sensitive() {
        b.bg(Hsla {
            a: 0.25,
            ..colors.fg
        })
        .into_any_element()
    } else {
        b.text_color(colors.dim()).into_any_element()
    }
}

fn button(
    id: &'static str,
    label: &'static str,
    cx: &mut Context<TerminalView>,
    action: impl Fn(&mut TerminalView, &mut Context<TerminalView>) + 'static,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .w(px(22.0))
        .h(px(22.0))
        .rounded(px(5.0))
        .cursor_pointer()
        .hover(|s| s.bg(theme::color(theme::HOVER)))
        .child(label)
        .on_press(cx.listener(move |v, _, _, cx| action(v, cx)))
}

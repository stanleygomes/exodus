//! Flutuantes com "vidro desenhado" (DESIGN.md "Vidro": camada tingida a
//! 90%, brilho de 1 px no topo, borda interna clara, sombra curta) e o
//! menu `≡` de ordenação (sessões e abas, separados).

use crate::motion::MotionExt as _;
use crate::press::Press;
use exodus_core::sort::SortMode;
use gpui::{
    BoxShadow, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, Styled,
    div, hsla, point, prelude::FluentBuilder, px,
};

use super::Root;
use super::theme::{self, FLOAT_BORDER, FLOAT_OPACITY, FLOAT_SHINE, FLOAT_TINT, HOVER, TEXT_DIM};

/// Painel flutuante de vidro desenhado (sem desfoque real: o GPUI não
/// desfoca o próprio conteúdo).
pub(super) fn float_panel() -> Div {
    div()
        .relative()
        .rounded(px(10.0))
        .bg(theme::with_alpha(FLOAT_TINT, FLOAT_OPACITY))
        .border_1()
        .border_color(theme::color(FLOAT_BORDER))
        .shadow(vec![BoxShadow {
            color: hsla(0.0, 0.0, 0.0, theme::FLOAT_SHADOW_ALPHA),
            offset: point(px(0.0), px(6.0)),
            blur_radius: px(theme::FLOAT_SHADOW_BLUR),
            spread_radius: px(0.0),
            inset: false,
        }])
        .overflow_hidden()
        .child(
            div()
                .absolute()
                .top_0()
                .left(px(10.0))
                .right(px(10.0))
                .h(px(1.0))
                .bg(theme::color(FLOAT_SHINE)),
        )
}

fn modes() -> [(SortMode, &'static str); 3] {
    [
        (SortMode::Manual, t!("sidebar.sort.manual")),
        (SortMode::Name, t!("sidebar.sort.name")),
        (SortMode::Activity, t!("sidebar.sort.activity")),
    ]
}

impl Root {
    /// O menu `≡`, acima do rodapé da lateral.
    pub(super) fn sort_menu(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let panel = float_panel()
            .w(px(200.0))
            .p(px(6.0))
            .text_size(px(12.5))
            .child(self.sort_group(true, cx))
            .child(div().h(px(1.0)).my(px(4.0)).bg(theme::color(FLOAT_BORDER)))
            .child(self.sort_group(false, cx));
        div()
            .id("menu-backdrop")
            // O clique fora só fecha o menu: não chega ao que está atrás.
            .occlude()
            .absolute()
            .size_full()
            .on_press(cx.listener(|this, _, _, cx| {
                this.menu = false;
                cx.notify();
            }))
            // Alinhado à direita da lateral, logo acima do botão `≡`.
            .child(
                div()
                    .absolute()
                    .left(px(super::SIDEBAR_W - 208.0))
                    .bottom(px(40.0))
                    .child(panel.pop_in("sort-pop")),
            )
    }

    fn sort_group(&self, sessions: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let current = if sessions {
            self.prefs.sessions
        } else {
            self.prefs.tabs
        };
        let title = if sessions {
            t!("sidebar.sort.sessions")
        } else {
            t!("sidebar.sort.tabs")
        };
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .px(px(8.0))
                    .py(px(3.0))
                    .text_size(px(11.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::color(TEXT_DIM))
                    .child(title),
            )
            .children(modes().into_iter().map(|(mode, label)| {
                let id = if sessions {
                    ("sort-s", mode as usize)
                } else {
                    ("sort-t", mode as usize)
                };
                div()
                    .id(id)
                    .px(px(8.0))
                    .h(px(26.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .rounded(px(6.0))
                    .hover(|s| s.bg(theme::color(HOVER)))
                    .on_press(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.set_sort(sessions, mode, cx);
                    }))
                    .child(div().w(px(16.0)).when(mode == current, |d| d.child("✓")))
                    .child(label)
            }))
    }
}

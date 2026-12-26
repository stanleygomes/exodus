//! O menu dos apps: o botão do painel (rodapé da lateral ou barra de
//! título) lista Git, Arquivos, Notas e Portas; clicar abre o app na borda da
//! direita da aba ou fecha, se já está nela.

use crate::motion::MotionExt as _;
use crate::press::Press;
use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, Styled, div, prelude::FluentBuilder,
    px,
};

use super::super::menu::float_panel;
use super::super::theme::{self, HOVER, TEXT_DIM};
use super::super::{Root, TITLEBAR_H};
use super::MenuAt;
use super::render::{app_icon, app_name};
use crate::workspace::dock::App;

/// Largura do menu.
const MENU_W: f32 = 190.0;

impl Root {
    /// Abre ou fecha o menu dos apps em `at`.
    pub(in crate::app) fn toggle_apps_menu(&mut self, at: MenuAt, cx: &mut Context<Self>) {
        self.panel.menu = match self.panel.menu {
            Some(_) => None,
            None => Some(at),
        };
        cx.notify();
    }

    /// Algum app aberto na aba ativa (o botão do painel acende).
    pub(in crate::app) fn has_apps(&self) -> bool {
        !self.shown_apps().is_empty()
    }

    /// O menu, se aberto.
    pub(in crate::app) fn apps_menu(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let at = self.panel.menu?;
        let open = self.shown_apps();
        let items = App::ALL.into_iter().map(|app| {
            let on = open.contains(&app);
            div()
                .id(("app-menu", app as usize))
                .px(px(8.0))
                .h(px(28.0))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .rounded(px(6.0))
                .hover(|s| s.bg(theme::color(HOVER)))
                .on_press(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.panel.menu = None;
                    this.toggle_app(app, window, cx);
                }))
                .child(div().w(px(14.0)).when(on, |d| d.child("✓")))
                .child(
                    gpui::svg()
                        .data(app_icon(app))
                        .size(px(14.0))
                        .text_color(theme::color(TEXT_DIM)),
                )
                .child(app_name(app))
        });
        let panel = float_panel()
            .w(px(MENU_W))
            .p(px(6.0))
            .text_size(px(12.5))
            .children(items);
        let place = div().absolute();
        let place = match at {
            MenuAt::Footer => place.left(px(8.0)).bottom(px(40.0)),
            MenuAt::Titlebar => place.right(px(theme::CARD_MARGIN)).top(px(TITLEBAR_H)),
        };
        Some(
            div()
                .id("apps-menu-backdrop")
                .occlude()
                .absolute()
                .size_full()
                .on_press(cx.listener(|this, _, _, cx| {
                    this.panel.menu = None;
                    cx.notify();
                }))
                .child(place.child(panel.pop_in("apps-pop"))),
        )
    }
}

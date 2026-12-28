//! Coluna principal: a barra de título (vazia, só arrasta a janela; com
//! a lateral recolhida, as abas da sessão) e os painéis da aba na tela,
//! cada um num cartão opaco (`pane_card.rs`).

use crate::press::Press;
use gpui::{
    Context, Div, IntoElement, ParentElement, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, px,
};

use super::chrome;
use super::pane_card::PANE_RADIUS;
use super::rows::Problem;
use super::theme::{self, BORDER, CARD_BG, CARD_MARGIN, SELECTED, TEXT_DIM, WINDOW_BG};
use super::{Root, TITLEBAR_H, TabKey};
use crate::terminal_view::Status;
use crate::workspace::TabKind;

impl Root {
    /// Barra de título da coluna principal (arrasta a janela). Com a
    /// lateral recolhida, as abas da sessão como pílulas e o `+`. Nos
    /// dois casos o botão do painel e os da janela.
    pub(super) fn main_titlebar(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let bar = div()
            .h(px(TITLEBAR_H))
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0));
        // Só com a lateral recolhida (aberta, os botões ficam nela): as
        // bolinhas da janela e as abas da sessão (`tabstrip`).
        let bar = bar
            .pl(px(8.0))
            .pr(px(CARD_MARGIN))
            .gap(px(4.0))
            .children(super::traffic::traffic_lights(window, cx))
            .child(self.sidebar_toggle(cx))
            .child(self.tab_strip(cx))
            .child(self.plus_button("main-plus", cx))
            .child(self.panel_button(cx));
        chrome::draggable(bar)
    }

    /// Recolhe/mostra a lateral (Ctrl+Shift+B).
    pub(super) fn sidebar_toggle(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        chrome::svg_button("sidebar-toggle", chrome::icon::SIDEBAR)
            .tooltip(super::history_tip::text(t!("action.sidebar_toggle")))
            .on_press(cx.listener(|this, _, _, cx| {
                this.sidebar = !this.sidebar;
                cx.notify();
            }))
    }

    /// O menu dos apps (Git · Arquivos · Notas), aceso com algum aberto.
    pub(super) fn panel_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        chrome::svg_button("panel-toggle", chrome::icon::PANEL)
            .when(self.has_apps(), |d| d.bg(theme::color(SELECTED)))
            .when(self.panel.menu.is_none(), |d| {
                d.tooltip(super::history_tip::text(t!("card.panel_tip")))
            })
            .on_press(cx.listener(|this, _, _, cx| {
                this.toggle_apps_menu(super::dock::MenuAt::Titlebar, cx);
            }))
    }

    /// O mesmo botão, no tamanho do rodapé da lateral.
    pub(super) fn panel_footer_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        chrome::footer_button("panel-toggle", chrome::icon::PANEL)
            .when(self.has_apps(), |d| d.bg(theme::color(SELECTED)))
            .when(self.panel.menu.is_none(), |d| {
                d.tooltip(super::history_tip::text(t!("card.panel_tip")))
            })
            .on_press(cx.listener(|this, _, _, cx| {
                this.toggle_apps_menu(super::dock::MenuAt::Footer, cx);
            }))
    }

    /// A coluna principal: a barra (ou a faixa que arrasta), os cartões
    /// e o aviso de desfazer flutuando embaixo.
    pub(super) fn main_column(
        &self,
        corner: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .bg(theme::solid(WINDOW_BG))
            .rounded_r(px(corner))
            .when(!self.sidebar, |d| d.rounded_l(px(corner)))
            // Lateral aberta: sem barra; os botões da janela ficam no topo
            // da lateral e só uma faixa da margem arrasta a janela.
            .map(|d| {
                if self.sidebar {
                    d.child(chrome::draggable(
                        div().flex_none().h(px(theme::CARD_MARGIN)),
                    ))
                } else {
                    d.child(self.main_titlebar(window, cx))
                }
            })
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_row()
                    .child(self.card(cx)),
            )
            .children(self.undo_toast(cx))
            .children(self.notice_toast(cx))
    }

    /// `+`: nova aba na sessão atual.
    pub(super) fn plus_button(
        &self,
        id: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        chrome::svg_button(id, chrome::icon::PLUS)
            .on_press(cx.listener(|this, _, _, cx| this.new_tab(None, cx)))
    }

    /// Os painéis da aba na tela (terminal: a árvore do multiplexador com
    /// os apps; editor: um cartão, ou a árvore com os apps), ou o texto
    /// de vazio/erro num cartão.
    pub(super) fn card(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        if let Some(welcome) = self.welcome_body(cx) {
            return self.card_frame(div().size_full().child(welcome), true);
        }
        if let Some(empty) = self.moses_empty(cx) {
            return self.card_frame(div().size_full().child(empty), true);
        }
        let tab = self
            .active
            .as_ref()
            .and_then(|k| Some((k, self.ws.tab(k)?)));
        // Editor só vira árvore com apps ao lado.
        let tree = tab
            .filter(|(k, t)| {
                let apps = self.dock(k).is_some_and(|d| !d.is_empty());
                (matches!(t.kind, TabKind::Terminal) || apps) && self.active_view().is_some()
            })
            .map(|(k, t)| self.pane_tree(k, t, cx));
        let body = match (tree, self.active_view()) {
            (Some(tree), _) => {
                let tree = self.with_diff_pane(tree, cx);
                return self.card_frame(div().size_full().flex().child(tree), false);
            }
            (None, Some(view)) => div().size_full().child(view.any_view()),
            (None, None) => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(13.0))
                .text_color(theme::color(TEXT_DIM))
                .child(self.empty_text()),
        };
        self.card_frame(body, true)
    }

    /// A moldura da área: margens e, com `card`, um cartão opaco em volta
    /// (editor e vazio; os painéis trazem o cartão deles).
    fn card_frame(&self, body: Div, card: bool) -> Div {
        div()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .px(px(CARD_MARGIN))
            .pb(px(CARD_MARGIN))
            .child(if card {
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .rounded(px(PANE_RADIUS))
                    .border_1()
                    .border_color(theme::color(BORDER))
                    .overflow_hidden()
                    .bg(theme::solid(CARD_BG))
                    .child(div().flex_1().min_h_0().child(body))
            } else {
                body
            })
    }

    fn empty_text(&self) -> String {
        if let Some(e) = &self.view_error {
            return t!("card.terminal_failed", error = e);
        }
        match self.ws.hosts.first().map(|h| &h.status) {
            Some(crate::workspace::HostStatus::Offline(why)) => {
                t!("card.no_connection", reason = why)
            }
            Some(crate::workspace::HostStatus::Connecting) => t!("status.connecting").to_owned(),
            _ if self.ws.all_tabs().is_empty() => t!("card.no_tabs").to_owned(),
            _ => t!("card.opening").to_owned(),
        }
    }

    /// O problema da conexão da aba `key` (só quando há), para a linha
    /// da lateral. Conectando é só os três pontos, sem linha de texto: a
    /// linha mudaria de altura e voltaria num instante (dono, 2026-12-15).
    pub(super) fn problem_text(&self, key: &TabKey, cx: &Context<Self>) -> Option<Problem> {
        let view = self.tab_view(key)?;
        let view = view.terminal()?;
        match view.read(cx).status() {
            Status::Connecting | Status::Reconnecting => Some(Problem::Loading),
            Status::Exited(code) => Some(Problem::Text(t!("card.exited", code = code))),
            Status::Closed(why) => Some(Problem::Text(why.clone())),
            Status::Live => None,
        }
    }

    /// Alguma aba aberta conectando (os pontos da lateral andam)?
    pub(super) fn any_tab_loading(&self, cx: &Context<Self>) -> bool {
        self.views
            .iter()
            .filter_map(|(_, v)| v.terminal())
            .any(|t| {
                matches!(
                    t.read(cx).status(),
                    Status::Connecting | Status::Reconnecting
                )
            })
    }
}

impl Root {
    /// O título da janela segue a aba ativa ("título — Exodus").
    pub(super) fn sync_window_title(&mut self, window: &mut Window) {
        let title: gpui::SharedString = match self.active.as_ref().and_then(|k| self.ws.tab(k)) {
            Some(tab) if !tab.title.is_empty() => tab.title.clone().into(),
            Some(tab) => crate::workspace::order::display_name(tab).to_owned().into(),
            None => gpui::SharedString::default(),
        };
        if title != self.window_title {
            let text = if title.is_empty() {
                "Exodus".to_owned() // no-i18n: nome do app
            } else {
                format!("{title} — Exodus")
            };
            window.set_window_title(&text);
            self.window_title = title;
        }
    }
}

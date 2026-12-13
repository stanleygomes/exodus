//! Barra de abas (DESIGN.md "Barra de título"): com a lateral recolhida,
//! as abas da sessão atual viram pílulas na barra de título, como no Rex
//! para macOS (ref: `mac/IMG_8012`, `IMG_8014`). Clique troca, × no
//! hover e o botão do meio fecham (as regras de `close_tab`), arrastar
//! reordena (a mesma ordem da lateral, `session.move_window`). Pílula de
//! largura flexível entre um mínimo e um máximo; sem espaço, a fila rola
//! (roda do mouse) e a ativa sempre aparece.

use crate::press::Press;
use gpui::{
    AnyElement, AppContext, Context, ElementId, InteractiveElement, IntoElement, MouseButton,
    ParentElement, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, div,
    prelude::FluentBuilder, px,
};

use super::chrome;
use super::drag::{Dragged, DropTarget};
use super::rows::{self, Ghost};
use super::sidebar::highlight;
use super::theme::{self, ACCENT, HOVER, SELECTED, TEXT_DIM};
use super::{Root, TabKey};
use crate::workspace::Tab;
use crate::workspace::order::display_name;

/// Altura da pílula.
const PILL_H: f32 = 32.0;
/// Largura mínima da pílula (abaixo disso, a fila rola).
const PILL_MIN: f32 = 132.0;
/// Largura máxima da pílula.
const PILL_MAX: f32 = 240.0;
/// Lado do ícone na pílula.
const ICON: f32 = 18.0;

/// Estado da fila: a rolagem e a última aba trazida à vista.
#[derive(Default)]
pub(super) struct Strip {
    scroll: ScrollHandle,
    shown: Option<TabKey>,
}

impl Root {
    /// Antes de desenhar: se a aba ativa mudou, rola a fila até ela (a
    /// aba nova aparece na hora, mesmo com a fila cheia).
    pub(super) fn follow_strip(&mut self) {
        if self.sidebar || self.strip.shown == self.active {
            return;
        }
        self.strip.shown.clone_from(&self.active);
        let Some(active) = self.active.clone() else {
            return;
        };
        let tabs = self.session_tabs(&active.host, &active.session);
        if let Some(pos) = tabs.iter().position(|k| *k == active) {
            self.strip.scroll.scroll_to_item(pos);
        }
    }

    /// A fila de pílulas da sessão atual (ocupa o meio da barra; a área
    /// vazia continua arrastando a janela).
    pub(super) fn tab_strip(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let pills: Vec<AnyElement> = self
            .strip_session()
            .map(|(host, session)| {
                self.session_tabs(&host, &session)
                    .iter()
                    .enumerate()
                    .filter_map(|(pos, key)| Some(self.pill(self.ws.tab(key)?, key, pos, cx)))
                    .collect()
            })
            .unwrap_or_default();
        div()
            .id("tab-strip")
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(4.0))
            .overflow_x_scroll()
            .track_scroll(&self.strip.scroll)
            .children(pills)
    }

    /// A sessão das pílulas: a da aba ativa ou a primeira.
    fn strip_session(&self) -> Option<(String, exodus_proto::SessionId)> {
        if let Some(k) = &self.active {
            return Some((k.host.clone(), k.session.clone()));
        }
        let host = self.ws.hosts.first()?;
        Some((host.id.clone(), host.sessions.first()?.id.clone()))
    }

    fn pill(&self, tab: &Tab, key: &TabKey, pos: usize, cx: &mut Context<Self>) -> AnyElement {
        let active = self.active.as_ref() == Some(key);
        let now = self.ws.agent_now_ms();
        let group = SharedString::from(format!("pill:{}", tab.window));
        let drag = Dragged {
            host: key.host.clone(),
            session: key.session.clone(),
            from: pos,
            tab: true,
            label: display_name(tab).to_owned().into(),
        };
        let target = DropTarget {
            host: key.host.clone(),
            session: key.session.clone(),
            tab: true,
        };
        let (k1, k2, k3) = (key.clone(), key.clone(), key.clone());
        let tip = (self.pane_menu.is_none()).then(|| super::strip_tip::builder(tab, now));
        div()
            .id(ElementId::Name(format!("pill:{}", tab.window).into()))
            .group(group.clone())
            // Do tamanho do conteúdo (até o máximo); sobra espaço à
            // direita para arrastar a janela.
            .flex_shrink_1()
            .min_w(px(PILL_MIN))
            .max_w(px(PILL_MAX))
            .h(px(PILL_H))
            .px(px(10.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .rounded(px(9.0))
            .text_size(px(15.0))
            .when(active, |d| d.bg(theme::color(SELECTED)))
            .when(!active, |d| d.text_color(theme::color(TEXT_DIM)))
            .hover(|st| st.bg(theme::color(HOVER)))
            // Segura o clique: sem isso a barra começa a mover a janela.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.close_tab(&k1, cx);
                }),
            )
            .on_press(cx.listener(move |this, _, window, cx| this.activate(&k2, window, cx)))
            .on_drag(drag, |d, _, _, cx| cx.new(|_| Ghost(d.label.clone())))
            .drag_over::<Dragged>(highlight(target.clone(), |st| {
                st.border_l_2().border_color(theme::color(ACCENT))
            }))
            .on_drop(cx.listener(move |this, d: &Dragged, _, cx| this.drop_on(d, &target, pos, cx)))
            .when_some(tip, |d, tip| d.tooltip(tip))
            .child(super::badge::tab_badge_with(tab, ICON, !active))
            .child(pill_text(tab))
            .child(marks(tab, now, group.clone()))
            .child(close_button(tab, k3, group, cx))
            .into_any_element()
    }
}

/// As marcas de estado (`•••`, selo de espera…); somem no hover, onde
/// entra o ×.
fn marks(tab: &Tab, now: i64, group: SharedString) -> impl IntoElement {
    div()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .group_hover(group, |st| st.hidden())
        .children(rows::state_marks(tab, now))
}

/// O × do hover (as mesmas regras e confirmação da lateral).
fn close_button(
    tab: &Tab,
    key: TabKey,
    group: SharedString,
    cx: &mut Context<Root>,
) -> impl IntoElement {
    chrome::small_svg_button(format!("pill-close:{}", tab.window), chrome::icon::CLOSE)
        .hidden()
        .group_hover(group, |st| st.flex())
        .on_press(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            this.close_tab(&key, cx);
        }))
}

/// Nome e, apagado, o caminho (sem caminho quando o nome é o título).
fn pill_text(tab: &Tab) -> impl IntoElement {
    let path = rows::secondary(tab);
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .child(
            div()
                .min_w_0()
                .flex_shrink_1()
                .truncate()
                .child(display_name(tab).to_owned()),
        )
        .when(!path.is_empty(), |d| {
            d.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(13.0))
                    .text_color(theme::color(TEXT_DIM))
                    .child(path),
            )
        })
}

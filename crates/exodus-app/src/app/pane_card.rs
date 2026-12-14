//! O desenho do multiplexador (`panes.rs`): a árvore de painéis da aba na
//! tela, cada painel um cartão de cantos bem arredondados (como no Rex
//! para iOS) com cabeçalho: à esquerda ícone, nome e caminho; à direita
//! dividir →, dividir ↓, maximizar e fechar. O espaço entre os cartões é
//! a alça de redimensionar (duplo clique = metade/metade).

use crate::press::Press;
use exodus_proto::BlockId;
use gpui::{
    AnyElement, AppContext, Context, CursorStyle, Div, InteractiveElement, IntoElement,
    MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, canvas, div, prelude::FluentBuilder, px,
};

use super::badge::sized_badge;
use super::chrome::{self, icon};
use super::live::PaneKey;
use super::pane_drag::PaneDrag;
use super::panes::SplitDrag;
use super::rows::secondary;
use super::theme::{self, ACCENT, BORDER, CARD_BG, TEXT, TEXT_DIM};
use super::{Root, TabKey};
use crate::workspace::Tab;
use crate::workspace::layout::{PaneLayout, PaneSplit, clamp_ratio, to_scaled};
use crate::workspace::order::display_name;

/// Espaço entre dois painéis (é a alça de redimensionar).
pub(super) const GAP: f32 = 6.0;
/// Raio dos cartões dos painéis (ver [`theme::PANE_RADIUS`]).
pub(super) const PANE_RADIUS: f32 = theme::PANE_RADIUS;
/// Altura do cabeçalho do painel.
const HEAD_H: f32 = 38.0;
/// Ícone do cabeçalho.
const HEAD_ICON: f32 = 17.0;

impl Root {
    /// A árvore de painéis da aba `key` (terminal do Rex).
    pub(super) fn pane_tree(&self, key: &TabKey, tab: &Tab, cx: &mut Context<Self>) -> AnyElement {
        let multi = tab.layout.as_ref().is_some_and(|l| l.len() > 1);
        if let Some(z) = &tab.zoomed {
            return self.pane_card(key, tab, z, multi, cx);
        }
        if multi && self.panes.narrow {
            return self.narrow_tree(key, tab, cx);
        }
        match &tab.layout {
            Some(l) => self.pane_node(key, tab, l, multi, cx),
            None => match &tab.block {
                Some(b) => self.pane_card(key, tab, b, false, cx),
                None => div().into_any_element(),
            },
        }
    }

    fn pane_node(
        &self,
        key: &TabKey,
        tab: &Tab,
        node: &PaneLayout,
        multi: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match node {
            PaneLayout::Leaf(b) => self.pane_card(key, tab, b, multi, cx),
            PaneLayout::Split(s) => self.split_node(key, tab, s, cx),
        }
    }

    fn split_node(
        &self,
        key: &TabKey,
        tab: &Tab,
        s: &PaneSplit,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = s.id.clone().unwrap_or_default();
        let ratio = self
            .panes
            .drag
            .as_ref()
            .filter(|d| d.split == id && d.tab == *key)
            .map_or_else(|| s.fraction(), |d| d.ratio);
        let side = |grow: f32, child: AnyElement| {
            div()
                .flex()
                .flex_basis(px(0.0))
                .flex_grow(grow)
                .min_w_0()
                .min_h_0()
                .child(child)
        };
        let before = self.pane_node(key, tab, &s.before, true, cx);
        let after = self.pane_node(key, tab, &s.after, true, cx);
        let bounds = self.panes.bounds.clone();
        let rec = id.clone();
        let probe = canvas(
            move |b, _, _| {
                bounds.borrow_mut().insert(rec, b);
            },
            |_, (), _, _| {},
        )
        .absolute()
        .size_full();
        div()
            .relative()
            .size_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .when(s.vertical, |d| d.flex_col())
            .child(probe)
            .child(side(ratio, before))
            .child(self.divider(key, s, id, cx))
            .child(side(1.0 - ratio, after))
            .into_any_element()
    }

    /// A alça entre dois painéis: arrastar move, duplo clique iguala.
    fn divider(&self, key: &TabKey, s: &PaneSplit, id: String, cx: &mut Context<Self>) -> Div {
        let (key, split) = (key.clone(), s.clone());
        let cursor = if s.vertical {
            CursorStyle::ResizeUpDown
        } else {
            CursorStyle::ResizeLeftRight
        };
        div()
            .flex_none()
            .when(s.vertical, |d| d.h(px(GAP)).w_full())
            .when(!s.vertical, |d| d.w(px(GAP)).h_full())
            .cursor(cursor)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if e.click_count >= 2 {
                        if let Some(border) = split.border(0.5) {
                            this.panes.drag = None;
                            this.send_border(&key, &border, cx);
                        }
                        return;
                    }
                    this.panes.drag = Some(SplitDrag {
                        tab: key.clone(),
                        split: id.clone(),
                        ratio: split.fraction(),
                        moved: false,
                    });
                    cx.notify();
                }),
            )
    }

    /// Arrastando a divisória (a raiz ouve o mouse enquanto dura).
    pub(super) fn on_split_drag(
        &mut self,
        e: &MouseMoveEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if e.pressed_button != Some(MouseButton::Left) {
            return self.end_split_drag(cx);
        }
        let Some(drag) = self.panes.drag.as_mut() else {
            return;
        };
        let Some(b) = self.panes.bounds.borrow().get(&drag.split).copied() else {
            return;
        };
        let vertical = self
            .ws
            .tab(&drag.tab)
            .and_then(|t| t.layout.as_ref())
            .and_then(|l| l.split(&drag.split))
            .is_some_and(|s| s.vertical);
        let (pos, start, size) = if vertical {
            (e.position.y, b.origin.y, b.size.height)
        } else {
            (e.position.x, b.origin.x, b.size.width)
        };
        let room = f32::from(size) - GAP;
        if room <= 0.0 {
            return;
        }
        drag.ratio = clamp_ratio((f32::from(pos - start) - GAP / 2.0) / room);
        drag.moved = true;
        cx.notify();
    }

    /// Soltou a divisória: guarda a proporção e manda ao Rex.
    pub(super) fn end_split_drag(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.panes.drag.take() else {
            return;
        };
        cx.notify();
        if !drag.moved {
            return;
        }
        let border = self
            .ws
            .set_split_ratio(&drag.tab, &drag.split, to_scaled(drag.ratio));
        if let Some(border) = border {
            self.send_border(&drag.tab, &border, cx);
        }
    }

    /// Um painel: cartão com cabeçalho e o terminal.
    pub(super) fn pane_card(
        &self,
        key: &TabKey,
        tab: &Tab,
        block: &BlockId,
        multi: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let focused = tab.block.as_ref() == Some(block);
        let view = self.views.get(&PaneKey::new(key, Some(block))).cloned();
        let group = SharedString::from(format!("pane:{block}"));
        let (k, b) = (key.clone(), block.clone());
        let handle = view.as_ref().map(|v| v.focus_handle(cx));
        let border = if focused && multi {
            theme::with_alpha(ACCENT >> 8, 0.45).into()
        } else {
            theme::color(BORDER)
        };
        let (b2, b3) = (block.clone(), block.clone());
        div()
            .id(SharedString::from(format!("pane-card:{block}")))
            .group(group.clone())
            .relative()
            .on_drag_move::<PaneDrag>(
                cx.listener(move |this, e, _, cx| this.pane_drag_move(&b2, e, cx)),
            )
            .on_drop(cx.listener(move |this, d: &PaneDrag, _, cx| this.drop_pane(d, &b3, cx)))
            .size_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .rounded(px(PANE_RADIUS))
            .border_1()
            .border_color(border)
            .overflow_hidden()
            .bg(theme::solid(CARD_BG))
            .capture_any_mouse_down(cx.listener(move |this, _, window, cx| {
                if let Some(h) = &handle {
                    window.focus(h, cx);
                }
                this.click_pane(&k, &b, cx);
            }))
            .child(self.pane_head(key, tab, block, focused, multi, group, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .children(view.map(|v| div().size_full().child(v.any_view()))),
            )
            .children(self.drop_overlay(block))
            .into_any_element()
    }

    /// Cabeçalho: ícone, nome e caminho; os botões à direita (sempre no
    /// painel focado, no hover nos outros).
    #[allow(clippy::too_many_arguments)]
    fn pane_head(
        &self,
        key: &TabKey,
        tab: &Tab,
        block: &BlockId,
        focused: bool,
        multi: bool,
        group: SharedString,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let pane = tab.pane(block).unwrap_or(tab);
        let drag = PaneDrag {
            tab: key.clone(),
            block: block.clone(),
            label: display_name(pane).to_owned().into(),
        };
        let strong = focused || !multi;
        let buttons = self.pane_buttons(key, tab, block, cx);
        let buttons = if strong {
            buttons
        } else {
            chrome::show_on_hover(buttons, group)
        };
        div()
            .id(SharedString::from(format!("pane-head:{block}")))
            .when(multi, |d| {
                d.on_drag(drag, |d, _, _, cx| {
                    cx.new(|_| super::rows::Ghost(d.label.clone()))
                })
            })
            // Painel sozinho: o cabeçalho arrasta a janela (não há barra).
            .when(!multi, chrome::draggable)
            .flex_none()
            .h(px(HEAD_H))
            .pl(px(14.0))
            .pr(px(8.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .text_size(px(14.0))
            .child(sized_badge(&pane.detection, false, HEAD_ICON))
            // Nome e caminho só com a sobra (base 0): os botões vêm
            // primeiro. Num painel estreito o nome de 240 px empurrava os
            // botões para fora do cartão e não dava para fechar.
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(7.0))
                    .child(
                        div()
                            .flex_shrink_1()
                            .min_w_0()
                            .max_w(px(260.0))
                            .truncate()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme::color(if strong { TEXT } else { TEXT_DIM }))
                            .child(display_name(pane).to_owned()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(theme::color(TEXT_DIM))
                            .child(secondary(pane)),
                    ),
            )
            .children(self.git_chip(key, pane, block, cx))
            .child(buttons)
    }

    fn pane_buttons(
        &self,
        key: &TabKey,
        tab: &Tab,
        block: &BlockId,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let zoomed = tab.zoomed.as_ref() == Some(block);
        let zoom_icon = if zoomed {
            icon::RESTORE
        } else {
            icon::MAXIMIZE
        };
        let at = Some((key.clone(), block.clone()));
        let button = |name: &str, svg: &'static [u8], tip: String| {
            chrome::svg_icon_button(format!("pane-{name}:{block}"), svg, 26.0, 15.0)
                .tooltip(super::history_tip::text(tip))
        };
        let (a1, a2, a3, a4) = (at.clone(), at.clone(), at.clone(), at);
        div()
            .id(SharedString::from(format!("pane-buttons:{block}")))
            // Sem espaço nem para os botões, cortam pela esquerda: o ×
            // (o último) fica sempre à vista.
            .flex_shrink_1()
            .min_w_0()
            .overflow_hidden()
            .justify_end()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(4.0))
            .child(
                button(
                    "right",
                    icon::SPLIT_RIGHT,
                    t!("action.pane_split_right").to_owned(),
                )
                .on_press(
                    cx.listener(move |this, _, _, cx| this.split_pane(a1.clone(), false, cx)),
                ),
            )
            .child(
                button(
                    "down",
                    icon::SPLIT_DOWN,
                    t!("action.pane_split_down").to_owned(),
                )
                .on_press(cx.listener(move |this, _, _, cx| this.split_pane(a2.clone(), true, cx))),
            )
            .child(
                button("zoom", zoom_icon, t!("action.pane_zoom").to_owned())
                    .on_press(cx.listener(move |this, _, _, cx| this.zoom_pane(a3.clone(), cx))),
            )
            .child(
                button("close", icon::CLOSE, t!("action.pane_close").to_owned())
                    .on_press(cx.listener(move |this, _, _, cx| this.close_pane(a4.clone(), cx))),
            )
    }
}

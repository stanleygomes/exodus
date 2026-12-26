//! O desenho da árvore da aba com os apps (`workspace::dock`): terminais
//! do Rex e os apps (Git, Arquivos, Notas) como cartões iguais, com a
//! mesma alça entre eles. A divisão de um app anda com mola como as do
//! Rex e abre do zero quando o app nasce.

use crate::press::Press;
use gpui::{
    AnimationExt as _, AnyElement, AppContext, Context, CursorStyle, Div, ElementId,
    InteractiveElement, IntoElement, MouseButton, MouseDownEvent, ParentElement, SharedString,
    SpringAnimation, SpringPlayback, StatefulInteractiveElement, Styled, div,
    prelude::FluentBuilder, px,
};

use super::super::chrome::{self, icon};
use super::super::pane_card::{GAP, HEAD_H, HEAD_ICON, PANE_RADIUS};
use super::super::panes::SplitDrag;
use super::super::theme::{self, ACCENT, BORDER, CARD_BG, TEXT, TEXT_DIM};
use super::super::{Root, TabKey};
use super::drag::AppDrag;
use crate::workspace::dock::{App, LocalNode, Node};
use crate::workspace::{Tab, TabKind};

/// ID da alça e da medida da divisão de um app.
fn split_id(app: App) -> String {
    format!("app-split:{}", app.key())
}

/// O nome do app no cabeçalho.
pub(in crate::app) fn app_name(app: App) -> &'static str {
    match app {
        App::Git => t!("panel.tab_git"),
        App::Files => t!("panel.tab_files"),
        App::Notes => t!("panel.tab_notes"),
        App::Ports => t!("panel.tab_ports"),
    }
}

/// O ícone do app.
pub(in crate::app) const fn app_icon(app: App) -> &'static [u8] {
    match app {
        App::Git => icon::GIT,
        App::Files => icon::FILES,
        App::Notes => icon::NOTE,
        App::Ports => icon::PORTS,
    }
}

/// Um lado da divisão, com a fatia `grow` do espaço.
fn side(grow: f32, child: AnyElement) -> Div {
    div()
        .flex()
        .flex_basis(px(0.0))
        .flex_grow(grow)
        .min_w_0()
        .min_h_0()
        .child(child)
}

impl Root {
    /// A árvore da aba `key`: os terminais do Rex (ou o editor) com os
    /// apps encaixados.
    pub(in crate::app) fn pane_tree(
        &self,
        key: &TabKey,
        tab: &Tab,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.panes.births.borrow_mut().visit(key, tab);
        let multi = tab.layout.as_ref().is_some_and(|l| l.len() > 1);
        let dock = self.dock(key);
        if let Some(app) = dock.and_then(|d| d.zoomed) {
            return self.app_card(key, app, cx);
        }
        if let Some(z) = &tab.zoomed {
            return self.pane_card(key, tab, z, multi, cx);
        }
        let apps = dock.is_some_and(|d| !d.is_empty());
        if (multi || apps) && self.panes.narrow {
            return self.narrow_tree(key, tab, cx);
        }
        let base = match tab.kind {
            TabKind::Terminal => Node::from_layout(tab.layout.as_ref(), tab.block.as_ref()),
            TabKind::Editor { .. } => Some(Node::Main),
        };
        let tree = match dock {
            Some(d) => d.tree(base),
            None => base,
        };
        let body = match &tree {
            Some(node) => self.dock_node(key, tab, node, multi, cx),
            None => div().into_any_element(),
        };
        div()
            .id("dock-root")
            .relative()
            .size_full()
            .flex()
            .child(self.bounds_probe("dock-root".to_owned()))
            .child(body)
            .children(self.root_drop_overlay(cx))
            .into_any_element()
    }

    fn dock_node(
        &self,
        key: &TabKey,
        tab: &Tab,
        node: &Node,
        multi: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match node {
            Node::Block(b) => self.pane_card(key, tab, b, multi, cx),
            Node::App(app) => self.app_card(key, *app, cx),
            Node::Main => self.main_card(),
            Node::Rex(r) => {
                let before = self.dock_node(key, tab, &r.before, multi, cx);
                let after = self.dock_node(key, tab, &r.after, multi, cx);
                self.split_node(key, &r.split, (before, after), cx)
            }
            Node::Local(l) => self.local_split(key, tab, l, multi, cx),
        }
    }

    /// O editor da aba, num cartão como os outros.
    fn main_card(&self) -> AnyElement {
        div()
            .size_full()
            .rounded(px(PANE_RADIUS))
            .border_1()
            .border_color(theme::color(BORDER))
            .overflow_hidden()
            .bg(theme::solid(CARD_BG))
            .children(self.active_view().map(|v| v.any_view()))
            .into_any_element()
    }

    /// A divisão de um app com o que ele ladeia.
    fn local_split(
        &self,
        key: &TabKey,
        tab: &Tab,
        l: &LocalNode,
        multi: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = split_id(l.app);
        let dragged = self
            .panes
            .drag
            .as_ref()
            .filter(|d| d.split == id && d.tab == *key)
            .map(|d| d.ratio);
        let mut spring = SpringAnimation::new(crate::motion::LAYOUT)
            .to(dragged.unwrap_or_else(|| l.fraction()))
            .playback(if dragged.is_some() {
                SpringPlayback::Completed
            } else {
                SpringPlayback::Running
            });
        if self.panel.born.borrow().as_ref() == Some(&l.app) {
            self.panel.born.replace(None);
            spring = spring.from(if l.side.before() { 0.0 } else { 1.0 });
        }
        let app = self.dock_node(key, tab, &l.app_node, multi, cx);
        let other = self.dock_node(key, tab, &l.other, multi, cx);
        let (before, after) = if l.side.before() {
            (app, other)
        } else {
            (other, app)
        };
        let vertical = l.side.vertical();
        let divider = self.app_divider(key, l, cx);
        div()
            .relative()
            .size_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .when(vertical, |d| d.flex_col())
            .child(self.bounds_probe(id.clone()))
            .with_spring(ElementId::Name(id.into()), spring, move |d, ratio| {
                let ratio = ratio.clamp(0.0, 1.0);
                d.child(side(ratio, before))
                    .child(divider)
                    .child(side(1.0 - ratio, after))
            })
            .into_any_element()
    }

    /// A alça da divisão de um app: arrastar muda a fatia, duplo clique
    /// iguala.
    fn app_divider(&self, key: &TabKey, l: &LocalNode, cx: &mut Context<Self>) -> Div {
        let (key, app, ratio) = (key.clone(), l.app, l.fraction());
        let vertical = l.side.vertical();
        div()
            .flex_none()
            .when(vertical, |d| d.h(px(GAP)).w_full())
            .when(!vertical, |d| d.w(px(GAP)).h_full())
            .cursor(if vertical {
                CursorStyle::ResizeUpDown
            } else {
                CursorStyle::ResizeLeftRight
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if e.click_count >= 2 {
                        this.panes.drag = None;
                        return this.set_app_ratio(&key, app, 0.5, cx);
                    }
                    this.panes.drag = Some(SplitDrag {
                        tab: key.clone(),
                        split: split_id(app),
                        ratio,
                        moved: false,
                        app: Some(app),
                    });
                    cx.notify();
                }),
            )
    }

    /// A divisória de `app` foi para `before` (fatia do lado de antes).
    pub(in crate::app) fn set_app_ratio(
        &mut self,
        key: &TabKey,
        app: App,
        before: f32,
        cx: &mut Context<Self>,
    ) {
        let first = self
            .dock(key)
            .and_then(|d| d.placement(app))
            .is_some_and(|p| p.side.before());
        let size = if first { before } else { 1.0 - before };
        self.edit_dock(key, |d| d.set_size(app, size), cx);
    }

    /// Um app: cartão com cabeçalho (arrasta, maximiza, fecha) e a vista.
    pub(in crate::app) fn app_card(
        &self,
        key: &TabKey,
        app: App,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let focused = self.panel.focused == Some(app);
        let border = if focused {
            theme::with_alpha(ACCENT >> 8, 0.45).into()
        } else {
            theme::color(BORDER)
        };
        let view = self
            .panel
            .view
            .as_ref()
            .and_then(|v| v.read(cx).existing(app));
        let body = match view {
            Some(v) => div().size_full().child(v),
            None => div()
                .p(px(14.0))
                .text_size(px(12.5))
                .text_color(theme::color(TEXT_DIM))
                .child(t!("notes.unavailable")),
        };
        let target = super::drag::Target::App(app);
        let t2 = target.clone();
        div()
            .id(SharedString::from(format!("app-card:{}", app.key())))
            .relative()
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
            .on_drag_move::<AppDrag>(cx.listener(move |r, e, _, cx| {
                r.app_drag_move(target.clone(), e, cx);
            }))
            .on_drop(cx.listener(|r, d: &AppDrag, _, cx| r.drop_app(d, cx)))
            .capture_any_mouse_down(cx.listener(move |r, _, window, cx| {
                if r.panel.focused != Some(app) {
                    r.focus_app(app, window, cx);
                }
            }))
            .child(self.app_head(key, app, focused, cx))
            .child(div().flex_1().min_h_0().child(body))
            .children(self.app_drop_overlay(&t2))
            .into_any_element()
    }

    fn app_head(
        &self,
        key: &TabKey,
        app: App,
        focused: bool,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let drag = AppDrag {
            tab: key.clone(),
            app,
            label: app_name(app).into(),
        };
        let zoomed = self.dock(key).is_some_and(|d| d.zoomed == Some(app));
        let button = |name: &str, svg: &'static [u8], tip: &str| {
            chrome::svg_icon_button(format!("app-{name}:{}", app.key()), svg, 26.0, 15.0)
                .tooltip(super::super::history_tip::text(tip.to_owned()))
        };
        let zoom_icon = if zoomed {
            icon::RESTORE
        } else {
            icon::MAXIMIZE
        };
        div()
            .id(SharedString::from(format!("app-head:{}", app.key())))
            .on_drag(drag, |d, _, _, cx| {
                cx.new(|_| super::super::rows::Ghost(d.label.clone()))
            })
            .flex_none()
            .h(px(HEAD_H))
            .pl(px(14.0))
            .pr(px(8.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .text_size(px(14.0))
            .child(
                gpui::svg()
                    .data(app_icon(app))
                    .size(px(HEAD_ICON - 2.0))
                    .flex_none()
                    .text_color(theme::color(if focused { ACCENT } else { TEXT_DIM })),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(theme::color(if focused { TEXT } else { TEXT_DIM }))
                    .child(app_name(app)),
            )
            .child(
                button("zoom", zoom_icon, t!("action.pane_zoom"))
                    .on_press(cx.listener(move |r, _, _, cx| r.zoom_app(app, cx))),
            )
            .child(
                button("close", icon::CLOSE, t!("action.pane_close"))
                    .on_press(cx.listener(move |r, _, w, cx| r.close_app(app, w, cx))),
            )
    }
}

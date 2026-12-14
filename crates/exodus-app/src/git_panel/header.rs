//! O topo do Git, no jeito da lateral (dono, 2026-12-14): o nome do
//! repositório em destaque, a branch numa pílula que abre a troca, o
//! quanto falta enviar/receber, de qual painel veio; embaixo, Mudanças ·
//! Histórico · Stash num controle segmentado, como no iOS.

use crate::press::Press;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, div,
    prelude::FluentBuilder, px,
};

use super::groups;
use super::target::Place;
use super::ui::{c, dim, icon};
use super::view::{GitView, Screen, Tab};
use crate::app::theme::{self, GROUP_BG, HOVER, ROW_SELECTED, TEXT, TEXT_DIM};

impl GitView {
    /// Repositório, branch e origem.
    pub(super) fn header(&self, cx: &mut Context<Self>) -> AnyElement {
        let repo = match &self.place {
            Place::Repo(root) => root
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
            _ => String::new(),
        };
        let from = if self.target.sticky {
            t!("git.origin_sticky").to_owned()
        } else {
            self.target
                .origin
                .as_ref()
                .map_or_else(String::new, |o| t!("git.origin_from", pane = o))
        };
        let branch = self.status.as_ref().map(|s| &s.branch);
        let (ahead, behind) = branch.map_or((0, 0), |b| (b.ahead, b.behind));
        let top = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                div()
                    .flex_shrink_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(15.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(c(TEXT))
                    .child(repo),
            )
            .child(div().flex_1())
            .when(ahead > 0, |d| d.child(dim(format!("↑{ahead}"))))
            .when(behind > 0, |d| d.child(dim(format!("↓{behind}"))))
            .when_some(self.busy, |d, label| d.child(dim(label)));
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .px(px(12.0))
            .pt(px(10.0))
            .pb(px(8.0))
            .child(top)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(self.branch_pill(cx))
                    .child(dim(from).truncate().min_w_0()),
            )
            .into_any_element()
    }

    /// A branch atual: clicar abre a troca/criação.
    fn branch_pill(&self, cx: &mut Context<Self>) -> AnyElement {
        let name = self
            .status
            .as_ref()
            .and_then(|s| s.branch.head.clone())
            .unwrap_or_else(|| t!("git.detached").to_owned());
        let glyph = |svg: &'static [u8], size: f32| {
            gpui::svg()
                .data(svg)
                .flex_none()
                .size(px(size))
                .text_color(c(TEXT_DIM))
        };
        div()
            .id("git-branch")
            .flex_none()
            .max_w(px(200.0))
            .h(px(24.0))
            .px(px(8.0))
            .flex()
            .items_center()
            .gap(px(5.0))
            .rounded(px(7.0))
            .bg(c(GROUP_BG))
            .hover(|s| s.bg(c(HOVER)))
            .text_size(px(12.5))
            .text_color(c(TEXT))
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_press(cx.listener(|v, _, w, cx| v.open_branches(w, cx)))
            .child(glyph(icon::BRANCH, 13.0))
            .child(div().min_w_0().truncate().child(SharedString::from(name)))
            .child(glyph(icon::CHEVRON, 12.0))
            .into_any_element()
    }

    /// Mudanças · Histórico · Stash.
    pub(super) fn segments(&self, cx: &mut Context<Self>) -> AnyElement {
        let count = self.status.as_ref().map_or(0, groups::total);
        let changes = if count > 0 {
            t!("git.tab.changes_count", count = count)
        } else {
            t!("git.tab.changes").to_owned()
        };
        div()
            .flex_none()
            .mx(px(12.0))
            .mb(px(8.0))
            .p(px(2.0))
            .flex()
            .rounded(px(9.0))
            .bg(c(GROUP_BG))
            .child(self.segment(Tab::Changes, changes, cx))
            .child(self.segment(Tab::History, t!("git.tab.history").to_owned(), cx))
            .child(self.segment(Tab::Stash, t!("git.tab.stash").to_owned(), cx))
            .into_any_element()
    }

    fn segment(&self, tab: Tab, label: String, cx: &mut Context<Self>) -> AnyElement {
        let active = self.tab == tab && self.screen == Screen::Main;
        div()
            .id(SharedString::from(format!("git-seg-{label}")))
            .flex_1()
            .min_w_0()
            .h(px(26.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(7.0))
            .text_size(px(12.5))
            .truncate()
            .map(|d| {
                if active {
                    d.bg(c(ROW_SELECTED))
                        .text_color(theme::on_selected(TEXT))
                        .font_weight(gpui::FontWeight::MEDIUM)
                } else {
                    d.text_color(c(TEXT_DIM)).hover(|s| s.text_color(c(TEXT)))
                }
            })
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_press(cx.listener(move |v, _, _, cx| v.set_tab(tab, cx)))
            .child(SharedString::from(label))
            .into_any_element()
    }
}

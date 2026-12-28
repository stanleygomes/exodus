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
use super::ops::Op;
use super::target::Place;
use super::ui::{self, c, dim, icon};
use super::view::{GitView, Screen, Tab};
use crate::app::theme::{self, GROUP_BG, HOVER, ROW_SELECTED, TEXT, TEXT_DIM};
use exodus_core::git::PullMode;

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
            .gap(px(2.0))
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
            .child(div().flex_1().min_w(px(6.0)))
            .when_some(self.busy, |d, _| {
                d.child(ui::spinner("git-head-spin", 13.0, c(TEXT_DIM)))
            })
            .children(self.remote_buttons(cx));
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .px(px(12.0))
            .pt(px(8.0))
            .pb(px(8.0))
            .child(top)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(self.branch_pill(cx))
                    .when(ahead > 0, |d| d.child(count_badge("↑", ahead)))
                    .when(behind > 0, |d| d.child(count_badge("↓", behind)))
                    .child(dim(from).truncate().min_w_0()),
            )
            .into_any_element()
    }

    /// Fetch, Pull e Push, à direita do nome.
    fn remote_buttons(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        vec![
            self.remote_button("git-fetch", icon::FETCH, t!("git.tip.fetch"), Op::Fetch, cx),
            self.remote_button(
                "git-pull",
                icon::PULL,
                t!("git.tip.pull"),
                Op::Pull(PullMode::FastForwardOnly),
                cx,
            ),
            self.remote_button("git-push", icon::PUSH, t!("git.tip.push"), Op::Push, cx),
        ]
    }

    /// Fetch, Pull ou Push: ícone com dica; parado enquanto algo roda.
    fn remote_button(
        &self,
        id: &'static str,
        svg: &'static [u8],
        tip: &'static str,
        op: Op,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let idle = self.busy.is_none();
        ui::icon_button(id, svg, tip)
            .when(!idle, |b| b.opacity(0.4))
            .on_press(cx.listener(move |v, _, _, cx| {
                if v.busy.is_none() {
                    v.run_op(op.clone(), cx);
                }
            }))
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
}

/// A contagem da aba: pílula pequena, cor de destaque na aba ativa.
fn tab_badge(n: usize, active: bool) -> AnyElement {
    let text = if n > 99 {
        "99+".to_owned()
    } else {
        n.to_string()
    };
    div()
        .flex_none()
        .min_w(px(16.0))
        .h(px(16.0))
        .px(px(4.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .text_size(px(10.5))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .map(|d| {
            if active {
                d.bg(c(theme::ACCENT)).text_color(theme::solid(0xFF_FFFF))
            } else {
                d.bg(c(HOVER)).text_color(c(TEXT_DIM))
            }
        })
        .child(SharedString::from(text))
        .into_any_element()
}

/// Selo pequeno do quanto falta enviar (↑) ou receber (↓).
fn count_badge(arrow: &str, n: u32) -> AnyElement {
    div()
        .flex_none()
        .px(px(6.0))
        .h(px(18.0))
        .flex()
        .items_center()
        .rounded_full()
        .bg(c(GROUP_BG))
        .text_size(px(11.0))
        .text_color(c(TEXT_DIM))
        .child(SharedString::from(format!("{arrow}{n}")))
        .into_any_element()
}

impl GitView {
    /// Mudanças · Histórico · Stash.
    pub(super) fn segments(&self, cx: &mut Context<Self>) -> AnyElement {
        let count = self.status.as_ref().map_or(0, groups::total);

        div()
            .flex_none()
            .mx(px(12.0))
            .mb(px(8.0))
            .p(px(2.0))
            .flex()
            .rounded(px(9.0))
            .bg(c(GROUP_BG))
            .child(self.segment(Tab::Changes, t!("git.tab.changes"), count, cx))
            .child(self.segment(Tab::History, t!("git.tab.history"), 0, cx))
            .child(self.segment(Tab::Stash, t!("git.tab.stash"), self.stashes.len(), cx))
            .into_any_element()
    }

    /// Uma aba; `count` > 0 vira um selo pequeno ao lado do nome.
    fn segment(
        &self,
        tab: Tab,
        label: &'static str,
        count: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let active = self.tab == tab && self.screen == Screen::Main;
        div()
            .id(SharedString::from(format!("git-seg-{label}")))
            .flex_auto()
            .min_w_0()
            .h(px(26.0))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(5.0))
            .px(px(6.0))
            .overflow_hidden()
            .rounded(px(7.0))
            .text_size(px(12.5))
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
            .child(div().min_w_0().truncate().child(label))
            .when(count > 0, |d| d.child(tab_badge(count, active)))
            .into_any_element()
    }
}

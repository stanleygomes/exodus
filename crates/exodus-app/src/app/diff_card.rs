//! O painel do diff ao lado dos terminais (dono, 2026-12-14): o diff que
//! o Git abre vai para um cartão igual aos dos painéis, à direita da
//! árvore da aba; clicar em outro arquivo troca o diff nele. Cabeçalho
//! com o nome do arquivo, a pasta, maximizar e fechar.

use gpui::{
    AnyElement, AppContext, Context, Entity, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
};

use super::Root;
use super::chrome::{self, icon};
use super::pane_card::{GAP, PANE_RADIUS};
use super::theme::{self, BORDER, CARD_BG, TEXT, TEXT_DIM};
use crate::git_panel::{DiffPane, GitView};
use crate::press::Press;

/// Altura do cabeçalho (a dos painéis de terminal).
const HEAD_H: f32 = 38.0;

impl Root {
    /// Cria a vista do painel do diff quando o Git abre o primeiro (ou o
    /// Git mudou de vista).
    pub(super) fn sync_diff_pane(&mut self, git: Entity<GitView>, cx: &mut Context<Self>) {
        let same = self
            .panel
            .diff_pane
            .as_ref()
            .is_some_and(|p| p.read(cx).git() == &git);
        if same || git.read(cx).diff_path().is_none() {
            return;
        }
        self.panel.diff_pane = Some(cx.new(|cx| DiffPane::new(git, cx)));
    }

    /// A árvore de painéis da aba com o painel do diff à direita, se há
    /// um diff aberto.
    pub(super) fn with_diff_pane(&self, tree: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        let Some(pane) = self.panel.diff_pane.clone() else {
            return tree;
        };
        let pane_ref = pane.read(cx);
        let Some(path) = pane_ref.git().read(cx).diff_path().map(str::to_owned) else {
            return tree;
        };
        let zoomed = pane_ref.zoomed;
        let side = |child: AnyElement| {
            div()
                .flex()
                .flex_basis(px(0.0))
                .flex_grow(1.0)
                .min_w_0()
                .min_h_0()
                .child(child)
        };
        div()
            .size_full()
            .flex()
            .when(!zoomed, |d| {
                d.child(side(tree)).child(div().flex_none().w(px(GAP)))
            })
            .child(side(self.diff_card(&pane, &path, zoomed, cx)))
            .into_any_element()
    }

    fn diff_card(
        &self,
        pane: &Entity<DiffPane>,
        path: &str,
        zoomed: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let head = self.diff_head(pane, path, zoomed, cx);
        div()
            .size_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .rounded(px(PANE_RADIUS))
            .border_1()
            .border_color(theme::color(BORDER))
            .overflow_hidden()
            .bg(theme::solid(CARD_BG))
            .child(head)
            .child(div().flex_1().min_h_0().child(pane.clone()))
            .into_any_element()
    }

    fn diff_head(
        &self,
        pane: &Entity<DiffPane>,
        path: &str,
        zoomed: bool,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
        let zoom_icon = if zoomed {
            icon::RESTORE
        } else {
            icon::MAXIMIZE
        };
        let (p1, p2) = (pane.clone(), pane.clone());
        div()
            .flex_none()
            .h(px(HEAD_H))
            .pl(px(14.0))
            .pr(px(8.0))
            .flex()
            .items_center()
            .gap(px(7.0))
            .text_size(px(14.0))
            .child(
                div()
                    .flex_shrink_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(theme::color(TEXT))
                    .child(SharedString::from(name.to_owned())),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(theme::color(TEXT_DIM))
                    .child(SharedString::from(dir.to_owned())),
            )
            .child(
                chrome::svg_icon_button("diff-zoom", zoom_icon, 26.0, 15.0)
                    .tooltip(super::history_tip::text(t!("action.pane_zoom")))
                    .on_press(cx.listener(move |_, _, _, cx| {
                        p1.update(cx, |p, cx| {
                            p.zoomed = !p.zoomed;
                            cx.notify();
                        });
                        cx.notify();
                    })),
            )
            .child(
                chrome::svg_icon_button("diff-close", icon::CLOSE, 26.0, 15.0)
                    .tooltip(super::history_tip::text(t!("action.pane_close")))
                    .on_press(cx.listener(move |_, _, _, cx| {
                        let git = p2.read(cx).git().clone();
                        git.update(cx, GitView::close_diff_pane);
                        cx.notify();
                    })),
            )
    }
}

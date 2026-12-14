//! O esqueleto da tela: cabeçalho (`header.rs`), as faixas de
//! erro/aviso/confirmação e o corpo da tela atual. Estados vazios: sem aba, sem repositório, remoto.

use crate::press::Press;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Render, SharedString,
    Styled, Window, div, prelude::FluentBuilder, px,
};

use super::ops::Op;
use super::target::Place;
use super::ui::{self, button, c, dim};
use super::view::{GitView, Screen, Tab};
use crate::app::theme::{TEXT, TEXT_DIM};
use exodus_core::git::InProgress;

impl GitView {
    fn empty(title: &str, hint: impl Into<SharedString>) -> AnyElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .p(px(16.0))
            .text_size(px(13.0))
            .text_color(c(TEXT))
            .child(SharedString::from(title.to_owned()))
            .child(dim(hint).text_center())
            .into_any_element()
    }

    /// Rebase/merge parado num conflito: continuar (sem conflito aberto)
    /// ou abortar.
    fn in_progress_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let op = self.in_progress?;
        let title = match op {
            InProgress::Rebase => t!("git.in_progress_rebase"),
            InProgress::Merge => t!("git.in_progress_merge"),
        };
        let open = self
            .status
            .as_ref()
            .is_some_and(|s| !s.conflicts.is_empty());
        let actions = div()
            .flex()
            .gap(px(4.0))
            .child(
                ui::primary("git-continue", t!("git.continue"), !open).on_press(cx.listener(
                    move |v, _, _, cx| {
                        if !open {
                            v.run_op(Op::Continue(op), cx);
                        }
                    },
                )),
            )
            .child(
                button("git-abort", t!("git.abort"))
                    .on_press(cx.listener(move |v, _, _, cx| v.run_op(Op::Abort(op), cx))),
            );
        Some(
            banner(
                ui::CONFIRM_BG,
                title.to_owned(),
                Some(t!("git.in_progress_detail").to_owned()),
            )
            .child(actions)
            .into_any_element(),
        )
    }

    fn banners(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if let Some(confirm) = &self.confirm {
            let op = confirm.op.clone();
            return Some(
                banner(ui::CONFIRM_BG, confirm.text.clone(), None)
                    .child(
                        div()
                            .flex()
                            .gap(px(4.0))
                            .child(
                                ui::primary("git-yes", confirm.yes, true).on_press(
                                    cx.listener(move |v, _, _, cx| v.run_op(op.clone(), cx)),
                                ),
                            )
                            .child(button("git-no", t!("dialog.cancel")).on_press(cx.listener(
                                |v, _, _, cx| {
                                    v.confirm = None;
                                    cx.notify();
                                },
                            ))),
                    )
                    .into_any_element(),
            );
        }
        if let Some(p) = &self.problem {
            let offer = self.problem_op.clone().map(|op| {
                let label = match &op {
                    Op::Pull(_) => t!("git.offer.rebase"),
                    _ => t!("git.offer.force_delete"),
                };
                ui::primary("git-offer", label, true)
                    .on_press(cx.listener(move |v, _, _, cx| v.run_op(op.clone(), cx)))
            });
            let close =
                button("git-problem-x", t!("dialog.close")).on_press(cx.listener(|v, _, _, cx| {
                    v.problem = None;
                    v.problem_op = None;
                    cx.notify();
                }));
            let actions = div().flex().gap(px(4.0)).children(offer).child(close);
            return Some(
                banner(ui::PROBLEM_BG, p.title.clone(), Some(p.detail.clone()))
                    .child(actions)
                    .into_any_element(),
            );
        }
        let notice = self.notice.clone()?;
        Some(
            div()
                .px(px(10.0))
                .py(px(4.0))
                .text_size(px(11.5))
                .text_color(c(TEXT_DIM))
                .child(notice)
                .into_any_element(),
        )
    }

    fn body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        match self.screen {
            Screen::Main => match self.tab {
                Tab::Changes => self.changes_body(cx),
                Tab::History => self.history_body(cx),
                Tab::Stash => self.stash_body(cx),
            },
            Screen::Conflict => self.conflict_body(cx),
            Screen::Detail => self.detail_body(cx),
            Screen::Branches => self.branches_body(cx),
        }
    }

    /// Troca a aba de baixo (carrega o que ela precisa).
    pub(super) fn set_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.tab = tab;
        self.screen = Screen::Main;
        self.diff = None;
        self.detail = None;
        match tab {
            Tab::History => self.more_history(0, cx),
            Tab::Stash => self.schedule_refresh(std::time::Duration::ZERO, cx),
            Tab::Changes => {}
        }
        cx.notify();
    }
}

/// Faixa colorida com o texto e, embaixo, o detalhe e os botões.
fn banner(bg: u32, title: String, detail: Option<String>) -> gpui::Div {
    div()
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .mx(px(12.0))
        .mb(px(8.0))
        .p(px(10.0))
        .rounded(px(10.0))
        .bg(c(bg))
        .text_size(px(12.5))
        .text_color(c(TEXT))
        .child(div().font_weight(gpui::FontWeight::MEDIUM).child(title))
        .when_some(detail.filter(|d| !d.is_empty()), |d, text| {
            d.child(dim(text).font_family("monospace"))
        })
}

impl Render for GitView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = div()
            .id("git")
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col();
        let content = match &self.place {
            Place::Remote => Self::empty(t!("git.remote_soon"), t!("git.remote_soon_detail")),
            Place::NoRepo(None) => Self::empty(t!("git.no_terminal"), t!("git.no_terminal_detail")),
            Place::NoRepo(Some(dir)) => Self::empty(
                t!("git.not_repo"),
                t!(
                    "git.not_repo_detail",
                    dir = crate::path_text::shorten_local(dir, 2)
                ),
            ),
            Place::Repo(_) if self.repo.is_none() => Self::empty(t!("editor.opening"), ""),
            Place::Repo(_) => {
                let body = self.body(cx);
                return root
                    .child(self.header(cx))
                    .children(self.in_progress_banner(cx))
                    .child(self.segments(cx))
                    .children(self.banners(cx))
                    .child(div().flex_1().min_h_0().child(body));
            }
        };
        root.child(content)
    }
}

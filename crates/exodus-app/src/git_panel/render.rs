//! O esqueleto da tela: cabeçalho (branch, ↑↓, fetch/pull/push), as abas
//! Mudanças · Histórico · Stash, as faixas de erro/aviso/confirmação e o
//! corpo da tela atual. Estados vazios: sem aba, sem repositório, remoto.

use crate::press::Press;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Render, SharedString,
    Styled, Window, div, prelude::FluentBuilder, px,
};

use super::groups;
use super::ops::Op;
use super::target::Place;
use super::ui::{self, button, c, dim};
use super::view::{GitView, Screen, Tab};
use crate::app::theme::{BORDER, SELECTED, TEXT, TEXT_DIM};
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

    /// De quem é este Git: o repositório e o painel de onde veio; fixado
    /// quando o painel focado não é repositório (dono, 2026-12-14).
    fn origin_bar(&self) -> AnyElement {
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
        div()
            .h(px(28.0))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(6.0))
            .px(px(12.0))
            .text_size(px(12.0))
            .child(
                div()
                    .flex_none()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(c(TEXT))
                    .child(repo),
            )
            .child(dim(from).truncate().min_w_0())
            .into_any_element()
    }

    /// A branch (clique troca) e o quanto ela está à frente/atrás. Sem
    /// fetch/pull/push: enviar é o botão azul da caixa do commit (dono,
    /// 2026-12-14).
    fn sync_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let branch = self.status.as_ref().map(|s| &s.branch);
        let name = branch
            .and_then(|b| b.head.clone())
            .unwrap_or_else(|| t!("git.detached").to_owned());
        let (ahead, behind) = branch.map_or((0, 0), |b| (b.ahead, b.behind));
        div()
            .h(px(32.0))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(4.0))
            .px(px(8.0))
            .child(
                button("git-branch", format!("⎇ {name} ▾"))
                    .text_color(c(TEXT))
                    .on_press(cx.listener(|v, _, w, cx| v.open_branches(w, cx))),
            )
            .when(ahead > 0, |d| d.child(dim(format!("↑{ahead}"))))
            .when(behind > 0, |d| d.child(dim(format!("↓{behind}"))))
            .child(div().flex_1())
            .when_some(self.busy, |d, label| d.child(dim(label)))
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

    fn tab_button(&self, tab: Tab, label: String, cx: &mut Context<Self>) -> AnyElement {
        let active = self.tab == tab && self.screen == Screen::Main;
        button(SharedString::from(format!("git-tab-{label}")), label)
            .when(active, |d| d.bg(c(SELECTED)).text_color(c(TEXT)))
            .on_press(cx.listener(move |v, _, _, cx| v.set_tab(tab, cx)))
            .into_any_element()
    }

    fn tabs(&self, cx: &mut Context<Self>) -> AnyElement {
        let count = self.status.as_ref().map_or(0, groups::total);
        let changes = if count > 0 {
            t!("git.tab.changes_count", count = count)
        } else {
            t!("git.tab.changes").to_owned()
        };
        div()
            .h(px(28.0))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(2.0))
            .px(px(6.0))
            .border_b_1()
            .border_color(c(BORDER))
            .child(self.tab_button(Tab::Changes, changes, cx))
            .child(self.tab_button(Tab::History, t!("git.tab.history").to_owned(), cx))
            .child(self.tab_button(Tab::Stash, t!("git.tab.stash").to_owned(), cx))
            .into_any_element()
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

    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        match self.screen {
            Screen::Main => match self.tab {
                Tab::Changes => self.changes_body(cx),
                Tab::History => self.history_body(cx),
                Tab::Stash => self.stash_body(cx),
            },
            Screen::Diff => self.diff_body(window, cx),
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
        .gap(px(4.0))
        .mx(px(8.0))
        .my(px(4.0))
        .p(px(8.0))
        .rounded(px(6.0))
        .bg(c(bg))
        .text_size(px(12.0))
        .text_color(c(TEXT))
        .child(title)
        .when_some(detail.filter(|d| !d.is_empty()), |d, text| {
            d.child(dim(text).font_family("monospace"))
        })
}

impl Render for GitView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
                let body = self.body(window, cx);
                return root
                    .child(self.origin_bar())
                    .child(self.sync_bar(cx))
                    .children(self.in_progress_banner(cx))
                    .child(self.tabs(cx))
                    .children(self.banners(cx))
                    .child(div().flex_1().min_h_0().child(body));
            }
        };
        root.child(content)
    }
}

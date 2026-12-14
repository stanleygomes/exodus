//! Aba Mudanças: a caixa do commit (contador de 72, amend, Ctrl+Enter) e
//! a lista em grupos, com stage/unstage num clique (botão no hover),
//! descartar com confirmação e clique no arquivo para abrir o diff.

use crate::press::Press;
use std::ops::Range;

use exodus_core::git::{ChangeKind, FileChange};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    SharedString, Styled, Window, div, prelude::FluentBuilder, px, uniform_list,
};

use super::diff_model::DiffSource;
use super::groups::{Entry, GroupKind};
use super::message;
use super::ops::Op;
use super::ui::{self, ROW_H, badge, button, c, dim};
use super::view::GitView;
use crate::app::theme::{BORDER, HOVER, TEXT, TEXT_DIM};

/// Uma linha da lista: cabeçalho do grupo ou arquivo.
#[derive(Debug, Clone, Copy)]
enum ListRow {
    Group(usize),
    Entry(usize, usize),
}

impl GitView {
    fn list_rows(&self) -> Vec<ListRow> {
        let mut rows = Vec::new();
        for (g, group) in self.groups.iter().enumerate() {
            rows.push(ListRow::Group(g));
            rows.extend((0..group.entries.len()).map(|e| ListRow::Entry(g, e)));
        }
        rows
    }

    /// Commit (ou amend) com a mensagem da caixa.
    pub(super) fn commit(&mut self, cx: &mut Context<Self>) {
        let text = self.message.read(cx).text();
        if text.trim().is_empty() {
            self.notice = Some(t!("git.commit.need_message").into());
            return cx.notify();
        }
        let staged = self.status.as_ref().is_some_and(|s| s.has_staged());
        if !staged && !self.amend {
            self.notice = Some(t!("git.commit.nothing_staged").into());
            return cx.notify();
        }
        self.run_op(
            Op::Commit {
                message: text,
                amend: self.amend,
            },
            cx,
        );
    }

    /// Liga/desliga o amend; ligado com a caixa vazia, traz a última
    /// mensagem.
    fn toggle_amend(&mut self, cx: &mut Context<Self>) {
        self.amend = !self.amend;
        if self.amend && self.message.read(cx).text().trim().is_empty() {
            self.spawn_git(
                cx,
                |repo| repo.last_message(),
                |v, result, cx| match result {
                    Ok(Some(msg)) if v.amend => {
                        v.message.update(cx, |m, cx| m.reset(msg.trim_end(), cx));
                    }
                    Ok(_) => {}
                    Err(e) => v.report(&e),
                },
            );
        }
        cx.notify();
    }

    fn on_message_key(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        if k.key == "enter" && k.modifiers.control {
            cx.stop_propagation();
            self.commit(cx);
        }
    }

    /// Nada para commitar: no lugar da caixa, o estado e o botão azul de
    /// enviar (puxa com rebase e envia; dono, 2026-12-14).
    fn push_box(&self, cx: &mut Context<Self>) -> AnyElement {
        let branch = self.status.as_ref().map(|s| &s.branch);
        let ahead = branch.map_or(0, |b| b.ahead);
        let published = branch.is_some_and(|b| b.upstream.is_some());
        let (state, label) = if !published {
            (
                t!("git.nothing_to_commit").to_owned(),
                t!("git.publish").to_owned(),
            )
        } else if ahead > 0 {
            (
                t!("git.ahead", count = ahead),
                t!("git.push_count", count = ahead),
            )
        } else {
            (t!("git.synced").to_owned(), t!("git.push").to_owned())
        };
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.0))
            .p(px(10.0))
            .border_b_1()
            .border_color(c(BORDER))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(c(TEXT))
                            .child(t!("git.nothing_to_commit")),
                    )
                    .child(dim(state)),
            )
            .child(
                ui::primary("git-sync", label, self.busy.is_none())
                    .on_press(cx.listener(|v, _, _, cx| v.run_op(Op::Sync, cx))),
            )
            .into_any_element()
    }

    /// Há algo para commitar (ou o amend está ligado)?
    fn has_work(&self) -> bool {
        self.amend
            || self.status.as_ref().is_some_and(|s| {
                !s.staged.is_empty()
                    || !s.changes.is_empty()
                    || !s.untracked.is_empty()
                    || !s.conflicts.is_empty()
            })
    }

    fn commit_box(&self, cx: &mut Context<Self>) -> AnyElement {
        if !self.has_work() {
            return self.push_box(cx);
        }
        let text = self.message.read(cx).text();
        let counter = message::counter(&text);
        let staged = self.status.as_ref().map_or(0, |s| s.staged.len());
        let label = if self.amend {
            t!("git.commit.amend").to_owned()
        } else if staged > 0 {
            t!("git.commit.count", count = staged)
        } else {
            t!("git.commit.commit").to_owned()
        };
        let ready = !text.trim().is_empty() && (staged > 0 || self.amend);
        let check = if self.amend {
            t!("git.commit.amend_on")
        } else {
            t!("git.commit.amend_off")
        };
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .p(px(8.0))
            .border_b_1()
            .border_color(c(BORDER))
            .child(
                div()
                    .h(px(76.0))
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(c(if counter.warn { ui::REMOVED } else { BORDER }))
                    .overflow_hidden()
                    .capture_key_down(cx.listener(Self::on_message_key))
                    .child(self.message.clone()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(dim(counter.text).when(counter.warn, |d| d.text_color(c(ui::REMOVED))))
                    .child(div().flex_1())
                    .child(
                        button("git-amend", check)
                            .on_press(cx.listener(|v, _, _, cx| v.toggle_amend(cx))),
                    )
                    .child(
                        ui::primary("git-commit", label, ready)
                            .on_press(cx.listener(|v, _, _, cx| v.commit(cx))),
                    ),
            )
            .into_any_element()
    }

    /// O corpo da aba Mudanças.
    pub(super) fn changes_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let rows = self.list_rows();
        let count = rows.len();
        let list = if count == 0 {
            div()
                .p(px(16.0))
                .child(dim(t!("git.clean")))
                .into_any_element()
        } else {
            uniform_list(
                "git-changes",
                count,
                cx.processor(move |v: &mut Self, range: Range<usize>, _, cx| {
                    range
                        .filter_map(|i| rows.get(i).copied())
                        .map(|r| v.list_row(r, cx))
                        .collect::<Vec<_>>()
                }),
            )
            .size_full()
            .into_any_element()
        };
        let hidden = self.status.as_ref().is_some_and(|s| s.untracked_hidden);
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(self.commit_box(cx))
            .child(div().flex_1().min_h_0().child(list))
            .when(hidden, |d| {
                d.child(
                    div()
                        .flex_none()
                        .p(px(8.0))
                        .child(dim(t!("git.untracked_hidden"))),
                )
            })
            .into_any_element()
    }

    fn list_row(&self, row: ListRow, cx: &mut Context<Self>) -> AnyElement {
        match row {
            ListRow::Group(g) => self.group_row(g, cx),
            ListRow::Entry(g, e) => self.entry_row(g, e, cx),
        }
    }

    fn group_row(&self, g: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(group) = self.groups.get(g) else {
            return div().into_any_element();
        };
        let kind = group.kind;
        let paths: Vec<String> = group.entries.iter().map(|e| e.path.clone()).collect();
        let action = match kind {
            GroupKind::Staged => Some((t!("git.unstage_all"), Op::Unstage(paths))),
            GroupKind::Changes | GroupKind::Untracked => {
                Some((t!("git.stage_all"), Op::Stage(paths)))
            }
            GroupKind::Conflicts => None,
        };
        let id = SharedString::from(format!("git-group-{g}"));
        div()
            .id(id.clone())
            .group(id.clone())
            .w_full()
            .h(px(ROW_H + 4.0))
            .flex()
            .items_center()
            .gap(px(6.0))
            .px(px(8.0))
            .text_size(px(11.0))
            .text_color(c(TEXT_DIM))
            .child(SharedString::from(kind.title().to_uppercase()))
            .child(SharedString::from(group.entries.len().to_string()))
            .child(div().flex_1())
            .when_some(action, |d, (label, op)| {
                d.child(
                    button(SharedString::from(format!("git-group-act-{g}")), label)
                        .invisible()
                        .group_hover(id, |s| s.visible())
                        .on_press(cx.listener(move |v, _, _, cx| v.run_op(op.clone(), cx))),
                )
            })
            .into_any_element()
    }

    fn entry_row(&self, g: usize, e: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some((kind, entry)) = self
            .groups
            .get(g)
            .and_then(|gr| gr.entries.get(e).map(|en| (gr.kind, en.clone())))
        else {
            return div().into_any_element();
        };
        let id = SharedString::from(format!("git-entry-{g}-{e}"));
        let open = entry.clone();
        div()
            .id(id.clone())
            .group(id.clone())
            .w_full()
            .h(px(ROW_H))
            .flex()
            .items_center()
            .gap(px(4.0))
            .pl(px(14.0))
            .pr(px(6.0))
            .text_size(px(12.5))
            .cursor_pointer()
            .hover(|s| s.bg(c(HOVER)))
            .on_press(cx.listener(move |v, _, _, cx| v.open_entry(kind, &open, cx)))
            .child(badge(entry.letter))
            .child(
                div()
                    .flex_none()
                    .text_color(c(TEXT))
                    .child(SharedString::from(entry.name().to_owned())),
            )
            .child(
                dim(entry.folder().to_owned())
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis(),
            )
            .child(
                div()
                    .flex()
                    .gap(px(2.0))
                    .invisible()
                    .group_hover(id, |s| s.visible())
                    .children(self.entry_actions(kind, &entry, g, e, cx)),
            )
            .into_any_element()
    }

    fn entry_actions(
        &self,
        kind: GroupKind,
        entry: &Entry,
        g: usize,
        e: usize,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let id = |what: &str| SharedString::from(format!("git-{what}-{g}-{e}"));
        let path = vec![entry.path.clone()];
        let mut out = Vec::new();
        if let Some(change) = entry.change.clone().filter(|_| kind != GroupKind::Staged) {
            let question = discard_question(&change);
            out.push(
                button(id("discard"), "↶")
                    .on_press(cx.listener(move |v, _, _, cx| {
                        v.ask(
                            &question,
                            t!("dialog.discard"),
                            Op::Discard(change.clone()),
                            cx,
                        );
                    }))
                    .into_any_element(),
            );
        }
        let (label, op) = match kind {
            GroupKind::Staged => ("−", Op::Unstage(path)),
            _ => ("+", Op::Stage(path)),
        };
        out.push(
            button(id("stage"), label)
                .text_size(px(14.0))
                .on_press(cx.listener(move |v, _, _, cx| v.run_op(op.clone(), cx)))
                .into_any_element(),
        );
        out
    }

    fn open_entry(&mut self, kind: GroupKind, entry: &Entry, cx: &mut Context<Self>) {
        let source = match kind {
            GroupKind::Conflicts => return self.open_conflict(entry.path.clone(), cx),
            GroupKind::Staged => DiffSource::Staged,
            GroupKind::Changes => DiffSource::Unstaged,
            GroupKind::Untracked => DiffSource::Untracked,
        };
        self.open_diff(entry.path.clone(), source, cx);
    }
}

fn discard_question(change: &FileChange) -> String {
    if change.kind == ChangeKind::Untracked {
        t!("git.ask_delete_untracked", path = change.path)
    } else {
        t!("git.ask_discard", path = change.path)
    }
}

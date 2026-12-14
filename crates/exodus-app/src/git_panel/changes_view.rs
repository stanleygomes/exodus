//! Aba Mudanças: a caixa do commit (`commit_view.rs`) e a lista em
//! grupos, no jeito da lateral (linhas de 28 px, cantos arredondados, o
//! arquivo aberto no diff marcado), com stage/unstage/descartar em ícones
//! no hover e clique no arquivo para abrir o diff no painel dele.

use crate::press::Press;
use std::ops::Range;

use exodus_core::git::{ChangeKind, FileChange};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, div,
    prelude::FluentBuilder, px, uniform_list,
};

use super::diff_model::DiffSource;
use super::groups::{Entry, GroupKind};
use super::ops::Op;
use super::ui::{self, badge, button, c, dim, icon};
use super::view::GitView;
use crate::app::theme::{self, ACCENT, HOVER, ROW_SELECTED, TEXT, TEXT_DIM};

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
            .h(px(30.0))
            .flex()
            .items_end()
            .pb(px(4.0))
            .px(px(14.0))
            .child(ui::section(kind.title(), group.entries.len()))
            .child(div().flex_1())
            .when_some(action, |d, (label, op)| {
                d.child(
                    button(SharedString::from(format!("git-group-act-{g}")), label)
                        .h(px(20.0))
                        .text_size(px(12.0))
                        .text_color(c(ACCENT))
                        .invisible()
                        .group_hover(id, |s| s.visible())
                        .on_press(cx.listener(move |v, _, _, cx| v.run_op(op.clone(), cx))),
                )
            })
            .into_any_element()
    }

    /// O arquivo está aberto no painel do diff?
    fn is_open(&self, kind: GroupKind, entry: &Entry) -> bool {
        let source = match kind {
            GroupKind::Staged => DiffSource::Staged,
            GroupKind::Changes => DiffSource::Unstaged,
            GroupKind::Untracked => DiffSource::Untracked,
            GroupKind::Conflicts => return false,
        };
        self.diff
            .as_ref()
            .is_some_and(|d| d.source == source && d.file.path() == entry.path)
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
        let on = self.is_open(kind, &entry);
        let row = div()
            .id(id.clone())
            .group(id.clone())
            .h_full()
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(8.0))
            .rounded(px(theme::ROW_RADIUS - 3.0))
            .text_size(px(13.0))
            .cursor_pointer()
            .map(|d| {
                if on {
                    d.bg(c(ROW_SELECTED)).text_color(theme::on_selected(TEXT))
                } else {
                    d.text_color(c(TEXT)).hover(|s| s.bg(c(HOVER)))
                }
            })
            .on_press(cx.listener(move |v, _, _, cx| v.open_entry(kind, &open, cx)))
            .child(badge(entry.letter))
            .child(
                div()
                    .flex_none()
                    .max_w(px(220.0))
                    .truncate()
                    .child(SharedString::from(entry.name().to_owned())),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(12.0))
                    .text_color(if on {
                        theme::on_selected(TEXT_DIM)
                    } else {
                        c(TEXT_DIM)
                    })
                    .child(SharedString::from(entry.folder().to_owned())),
            )
            .child(ui::hover_actions(
                id,
                self.entry_actions(kind, &entry, g, e, cx),
            ));
        div()
            .w_full()
            .h(px(ui::LIST_ROW_H))
            .px(px(6.0))
            .child(row)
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
                ui::icon_button(id("discard"), icon::DISCARD, t!("git.discard_tip"))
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
        let (svg, tip, op) = match kind {
            GroupKind::Staged => (icon::UNSTAGE, t!("git.unstage_tip"), Op::Unstage(path)),
            _ => (icon::STAGE, t!("git.stage_tip"), Op::Stage(path)),
        };
        out.push(
            ui::icon_button(id("stage"), svg, tip)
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

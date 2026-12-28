//! Aba Mudanças: a caixa do commit (`commit_view.rs`) e a lista em
//! grupos, cada arquivo numa linha no jeito da aba Arquivos
//! (`entry_row.rs`); clique no arquivo abre o diff no painel dele.

use crate::press::Press;
use std::ops::Range;

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, div,
    prelude::FluentBuilder, px, uniform_list,
};

use super::entry_row::Look;
use super::groups::{Entry, GroupKind};
use super::ops::Op;
use super::ui::{self, button, c, dim};
use super::view::GitView;
use crate::app::theme::ACCENT;

/// Um arquivo da lista, para andar com o teclado.
pub(super) struct Spot {
    /// A linha na lista (para rolar até ela).
    pub row: usize,
    /// O grupo.
    pub kind: GroupKind,
    /// O arquivo.
    pub entry: Entry,
}

/// Uma linha da lista: cabeçalho do grupo, pasta (na árvore) ou
/// arquivo (grupo, índice, profundidade).
#[derive(Debug, Clone)]
pub(super) enum ListRow {
    Group(usize),
    Folder(usize, FolderRow),
    Entry(usize, usize, usize),
}

/// Uma pasta na árvore.
#[derive(Debug, Clone)]
pub(super) struct FolderRow {
    pub path: String,
    pub name: SharedString,
    pub depth: usize,
    pub open: bool,
}

impl GitView {
    /// Os arquivos na ordem da lista.
    pub(super) fn spots(&self) -> Vec<Spot> {
        self.list_rows()
            .into_iter()
            .enumerate()
            .filter_map(|(row, r)| match r {
                ListRow::Entry(g, e, _) => {
                    let group = self.groups.get(g)?;
                    let entry = group.entries.get(e)?.clone();
                    Some(Spot {
                        row,
                        kind: group.kind,
                        entry,
                    })
                }
                ListRow::Group(_) | ListRow::Folder(..) => None,
            })
            .collect()
    }

    fn list_rows(&self) -> Vec<ListRow> {
        let mut rows = Vec::new();
        let q = self.list.query.as_str();
        for (g, group) in self.groups.iter().enumerate() {
            let hits: Vec<usize> = (0..group.entries.len())
                .filter(|&e| super::list_filter::matches(&group.entries[e].path, q))
                .collect();
            if hits.is_empty() {
                continue;
            }
            rows.push(ListRow::Group(g));
            if self.list.tree {
                rows.extend(self.tree_rows(g, &hits));
            } else {
                rows.extend(hits.into_iter().map(|e| ListRow::Entry(g, e, 0)));
            }
        }
        rows
    }

    /// O corpo da aba Mudanças.
    pub(super) fn changes_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let rows = self.list_rows();
        let count = rows.len();
        let filtering = !self.list.query.trim().is_empty();
        let list = if count == 0 {
            div()
                .p(px(16.0))
                .child(dim(if filtering {
                    t!("git.filter_none")
                } else {
                    t!("git.clean")
                }))
                .into_any_element()
        } else {
            uniform_list(
                "git-changes",
                count,
                cx.processor(move |v: &mut Self, range: Range<usize>, window, cx| {
                    let focused = v.list.focus.is_focused(window);
                    range
                        .filter_map(|i| rows.get(i).cloned().map(|r| v.list_row(i, r, focused, cx)))
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(&self.list.scroll)
            .size_full()
            .into_any_element()
        };
        let hidden = self.status.as_ref().is_some_and(|s| s.untracked_hidden);
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(self.commit_box(cx))
            .when(count > 0 || filtering, |d| d.child(self.filter_view(cx)))
            .child(
                div()
                    .id("git-list")
                    .track_focus(&self.list.focus)
                    .on_key_down(cx.listener(Self::on_list_key))
                    .flex_1()
                    .min_h_0()
                    .child(list),
            )
            .children(self.row_menu_view(cx))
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

    fn list_row(
        &self,
        i: usize,
        row: ListRow,
        focused: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match row {
            ListRow::Group(g) => self.group_row(g, cx),
            ListRow::Folder(g, f) => self.folder_row(g, &f, i % 2 == 1, cx),
            ListRow::Entry(g, e, depth) => {
                let look = self.look_of(g, e, focused, i % 2 == 1);
                self.entry_row((g, e, depth), look, cx)
            }
        }
    }

    /// Com a lista focada a pílula é do cursor e o arquivo aberto fica
    /// cinza; sem foco, a pílula é do arquivo aberto no diff.
    fn look_of(&self, g: usize, e: usize, focused: bool, odd: bool) -> Look {
        let Some((kind, entry)) = self
            .groups
            .get(g)
            .and_then(|gr| gr.entries.get(e).map(|en| (gr.kind, en)))
        else {
            return Look::Plain(false);
        };
        let open = self.is_open(kind, entry);
        let cursor = self
            .list
            .cursor
            .as_ref()
            .is_some_and(|(k, p)| *k == kind && *p == entry.path);
        match (focused, cursor, open) {
            (true, true, _) | (false, _, true) => Look::Pill,
            (true, false, true) => Look::Inactive,
            _ => Look::Plain(odd),
        }
    }

    fn group_row(&self, g: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(group) = self.groups.get(g) else {
            return div().into_any_element();
        };
        let kind = group.kind;
        // Com busca, "tudo" é o que está na tela.
        let paths: Vec<String> = group
            .entries
            .iter()
            .filter(|e| super::list_filter::matches(&e.path, &self.list.query))
            .map(|e| e.path.clone())
            .collect();
        let shown = paths.len();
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
            .child(ui::section(kind.title(), shown))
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
}

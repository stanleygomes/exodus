//! Os arquivos de um commit (do histórico) ou de um stash: título, hash
//! (copiar), autor/data e a lista com +/−; clique abre o diff.

use crate::press::Press;
use exodus_core::git::{FileDiff, FileState, LineKind};
use gpui::{
    AnyElement, ClipboardItem, Context, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
};

use super::diff_model::{DiffDoc, DiffSource};
use super::entry_row::{letter, name_and_folder};
use super::ui::{LIST_ROW_H, button, c, dim};
use super::view::{Detail, GitView, Screen};
use crate::app::theme::{BORDER, HOVER, TEXT};
use crate::files::glyph::glyph;
use crate::files::kind;

fn state_letter(f: &FileDiff) -> char {
    match f.state {
        FileState::Added => 'A',
        FileState::Deleted => 'D',
        FileState::Renamed => 'R',
        FileState::Copied => 'C',
        FileState::Modified => 'M',
    }
}

/// O autor no `meta` ("Nome · há 2 dias"); stash não tem autor.
fn author(meta: &str) -> &str {
    meta.split(" · ").next().unwrap_or(meta)
}

fn stats(f: &FileDiff) -> (usize, usize) {
    let lines = f.hunks.iter().flat_map(|h| &h.lines);
    let count = |k: LineKind| lines.clone().filter(|l| l.kind == k).count();
    (count(LineKind::Added), count(LineKind::Removed))
}

impl GitView {
    /// Lê os arquivos de um commit ou stash e abre a tela.
    pub(super) fn open_detail(
        &mut self,
        title: String,
        meta: String,
        hash: String,
        source: DiffSource,
        cx: &mut Context<Self>,
    ) {
        let src = source.clone();
        self.spawn_git(
            cx,
            move |repo| match &src {
                DiffSource::Stash(i) => repo.stash_diff(*i),
                DiffSource::Commit(h) => repo.show_commit(h),
                _ => Ok(Vec::new()),
            },
            move |v, result, _| match result {
                Ok(files) => {
                    v.detail = Some(Detail {
                        title,
                        meta,
                        hash,
                        source,
                        files,
                    });
                    v.screen = Screen::Detail;
                }
                Err(e) => v.report(&e),
            },
        );
    }

    /// A tela dos arquivos.
    pub(super) fn detail_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(detail) = self.detail.clone() else {
            return div().into_any_element();
        };
        let rows: Vec<AnyElement> = detail
            .files
            .iter()
            .enumerate()
            .map(|(i, f)| self.detail_row(i, f, &detail.source, cx))
            .collect();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(Self::detail_header(&detail, cx))
            .child(
                div()
                    .id("git-detail-files")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(rows),
            )
            .into_any_element()
    }

    fn detail_header(detail: &Detail, cx: &mut Context<Self>) -> AnyElement {
        let short: String = detail.hash.chars().take(10).collect();
        let hash = detail.hash.clone();
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .p(px(8.0))
            .border_b_1()
            .border_color(c(BORDER))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(
                        button("git-detail-back", "←").on_press(cx.listener(|v, _, _, cx| {
                            v.screen = Screen::Main;
                            v.detail = None;
                            cx.notify();
                        })),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(12.5))
                            .text_color(c(TEXT))
                            .child(SharedString::from(detail.title.clone())),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .when(matches!(detail.source, DiffSource::Commit(_)), |d| {
                        d.child(super::avatar::avatar(author(&detail.meta), 18.0))
                    })
                    .child(
                        dim(format!("{short} · {}", detail.meta))
                            .min_w_0()
                            .truncate(),
                    )
                    .child(button("git-copy-hash", t!("git.copy_hash")).on_press(
                        move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(hash.clone()))
                        },
                    )),
            )
            .into_any_element()
    }

    fn detail_row(
        &self,
        i: usize,
        f: &FileDiff,
        source: &DiffSource,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (added, removed) = stats(f);
        let path = f.path();
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
        let file = f.clone();
        let src = source.clone();
        div()
            .id(("git-detail-file", i))
            .h(px(LIST_ROW_H))
            .flex()
            .items_center()
            .gap(px(6.0))
            .px(px(10.0))
            .text_size(px(13.0))
            .text_color(c(TEXT))
            .cursor_pointer()
            .hover(|s| s.bg(c(HOVER)))
            .on_press(cx.listener(move |v, _, _, cx| {
                v.show_diff(DiffDoc::new(file.clone(), src.clone(), v.layout));
                cx.notify();
            }))
            .child(glyph(kind::of(std::path::Path::new(path), false), false))
            .child(name_and_folder(name, folder, false, true))
            .child(div().flex_1())
            .child(dim(format!("+{added} −{removed}")).flex_none())
            .child(letter(state_letter(f), false))
            .into_any_element()
    }
}

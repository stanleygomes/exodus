//! Tela da lista: busca + botão de nota nova e as notas (título, prévia e
//! há quanto tempo mudou), as mais recentes primeiro.

use crate::press::Press;
use std::time::SystemTime;

use exodus_core::notes::NoteSummary;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
};

use super::style::button;
use super::view::NotesView;
use crate::app::theme::color as ui_color;
use crate::app::theme::{BORDER, HOVER, TEXT_DIM};

impl NotesView {
    /// A lista com a busca no topo.
    pub(super) fn list_screen(&self, cx: &mut Context<Self>) -> AnyElement {
        let notes = self.state.as_ref().map_or(&[][..], |s| s.notes());
        let searching = self.state.as_ref().is_some_and(|s| !s.query().is_empty());
        let now = SystemTime::now();
        let rows: Vec<AnyElement> = notes
            .iter()
            .enumerate()
            .map(|(i, n)| self.row(i, n, now, cx))
            .collect();
        let empty = if searching {
            "Nada encontrado"
        } else {
            "Nenhuma nota. + Nova cria a primeira."
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .p(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .h(px(28.0))
                            .rounded(px(6.0))
                            .overflow_hidden()
                            .child(self.search.clone()),
                    )
                    .child(
                        button("note-new", "+ Nova")
                            .on_press(cx.listener(|v, _, window, cx| v.create(window, cx))),
                    ),
            )
            .children(self.error_line())
            .child(div().h(px(1.0)).bg(ui_color(BORDER)))
            .child(
                div()
                    .id("notes-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(rows)
                    .when(notes.is_empty(), |d| {
                        d.child(
                            div()
                                .p(px(14.0))
                                .text_size(px(12.5))
                                .text_color(ui_color(TEXT_DIM))
                                .child(empty),
                        )
                    }),
            )
            .into_any_element()
    }

    fn row(
        &self,
        i: usize,
        n: &NoteSummary,
        now: SystemTime,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = n.id.clone();
        let age = now
            .duration_since(n.modified)
            .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
        div()
            .id(("note-row", i))
            .px(px(12.0))
            .py(px(7.0))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .border_b_1()
            .border_color(ui_color(BORDER))
            .hover(|s| s.bg(ui_color(HOVER)))
            .on_press(cx.listener(move |v, _, window, cx| v.open_note(&id, window, cx)))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(13.0))
                            .child(n.title.clone()),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(11.0))
                            .text_color(ui_color(TEXT_DIM))
                            .child(crate::git_panel::history::relative(0, age / 1000)),
                    ),
            )
            .when(!n.preview.is_empty(), |d| {
                d.child(
                    div()
                        .truncate()
                        .text_size(px(11.5))
                        .text_color(ui_color(TEXT_DIM))
                        .child(plain(&n.preview)),
                )
            })
            .into_any_element()
    }

    /// Erro da última operação, se houver.
    pub(super) fn error_line(&self) -> Option<AnyElement> {
        let e = self.error.clone()?;
        Some(
            div()
                .px(px(12.0))
                .pb(px(6.0))
                .text_size(px(11.5))
                .text_color(ui_color(0xf871_71ff))
                .child(e)
                .into_any_element(),
        )
    }
}

/// A prévia sem as marcas do Markdown (`- [x] **a**` → `a`): na lista,
/// asteriscos e crases soltos só atrapalham a leitura.
fn plain(line: &str) -> String {
    let mut text = line.trim_start();
    for prefix in ["#", "- ", "* ", "+ ", "> ", "[ ] ", "[x] ", "[X] "] {
        while let Some(rest) = text.strip_prefix(prefix) {
            text = rest.trim_start();
        }
    }
    text.replace("**", "").replace(['`', '*'], "")
}

#[cfg(test)]
mod tests {
    use super::plain;

    #[test]
    fn previa_sai_sem_markdown() {
        assert_eq!(plain("- [x] `make check` verde"), "make check verde");
        assert_eq!(
            plain("Decidido: **Git** e **Notas**."),
            "Decidido: Git e Notas."
        );
        assert_eq!(plain("## Título"), "Título");
    }
}

//! A lista no jeito do Apple Notes: busca + "Nova" no topo e as notas em
//! seções por data (Hoje, Ontem, Últimos 7 dias...). Cada linha: título
//! em negrito, a data curta e a prévia da segunda linha; a nota da aba
//! ativa fica marcada. Clique direito pergunta se apaga. Com busca, a
//! lista é plana (na ordem da relevância).

use crate::press::Press;

use exodus_core::notes::NoteSummary;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};

use super::dates::{self, Section};
use super::style::button;
use super::view::NotesView;
use crate::app::theme::{self, BORDER, DIVIDER, HOVER, ROW_SELECTED, TEXT, TEXT_DIM};

impl NotesView {
    /// As linhas, com o título de cada seção antes da primeira dela.
    fn rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let notes = self.state.as_ref().map_or(&[][..], |s| s.notes());
        let flat = self.state.as_ref().is_some_and(|s| !s.query().is_empty());
        let now = dates::local(std::time::SystemTime::now());
        let mut out = Vec::with_capacity(notes.len() + 6);
        let mut last: Option<Section> = None;
        for (i, n) in notes.iter().enumerate() {
            let when = dates::local(n.modified);
            let section = dates::section(when, now);
            if !flat && last != Some(section) {
                out.push(section_title(section.label(), last.is_none()));
                last = Some(section);
            } else if i > 0 {
                out.push(
                    div()
                        .mx(px(18.0))
                        .h(px(1.0))
                        .bg(theme::color(DIVIDER))
                        .into_any_element(),
                );
            }
            out.push(self.row(i, n, dates::short(when, now), cx));
        }
        out
    }

    fn row(&self, i: usize, n: &NoteSummary, when: String, cx: &mut Context<Self>) -> AnyElement {
        let selected = self
            .active
            .as_deref()
            .is_some_and(|p| p.file_stem().is_some_and(|s| *s == *n.id));
        let (id, id2) = (n.id.clone(), n.id.clone());
        let title = if n.title.is_empty() {
            t!("notes.untitled").to_owned()
        } else {
            n.title.clone()
        };
        let second = second_line(when, &n.preview, selected);
        div()
            .id(("note-row", i))
            .mx(px(8.0))
            .px(px(10.0))
            .py(px(7.0))
            .rounded(px(8.0))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .when(selected, |d| {
                d.bg(theme::color(ROW_SELECTED))
                    .text_color(theme::on_selected(TEXT))
            })
            .when(!selected, |d| d.hover(|s| s.bg(theme::color(HOVER))))
            .on_press(cx.listener(move |v, _, _, cx| v.open(&id, cx)))
            .on_aux_click(cx.listener(move |v, e: &gpui::ClickEvent, _, cx| {
                if e.is_secondary() {
                    v.ask_delete(&id2, cx);
                }
            }))
            .child(
                div()
                    .truncate()
                    .text_size(px(13.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(second)
            .children(self.confirm_strip(n, cx))
            .into_any_element()
    }

    /// "Apagar esta nota? Apagar · Cancelar", sob a linha pedida.
    fn confirm_strip(&self, n: &NoteSummary, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.confirm.as_deref() != Some(n.id.as_str()) {
            return None;
        }
        let id = n.id.clone();
        Some(
            div()
                .pt(px(4.0))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .text_size(px(12.0))
                .child(div().flex_1().child(t!("notes.ask_trash")))
                .child(
                    button("note-trash", t!("notes.trash"))
                        .text_color(theme::color(0xf871_71ff))
                        .on_press(cx.listener(move |v, _, _, cx| v.delete(&id, cx))),
                )
                .child(
                    button("note-keep", t!("notes.cancel")).on_press(cx.listener(|v, _, _, cx| {
                        v.confirm = None;
                        cx.notify();
                    })),
                )
                .into_any_element(),
        )
    }

    fn top_bar(&self, cx: &mut Context<Self>) -> AnyElement {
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
                button("note-new", t!("notes.new"))
                    .on_press(cx.listener(|v, _, _, cx| v.create(cx))),
            )
            .into_any_element()
    }

    /// Erro da última operação, se houver.
    fn error_line(&self) -> Option<AnyElement> {
        let e = self.error.clone()?;
        Some(
            div()
                .px(px(12.0))
                .pb(px(6.0))
                .text_size(px(11.5))
                .text_color(theme::color(0xf871_71ff))
                .child(e)
                .into_any_element(),
        )
    }
}

impl Render for NotesView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = self.rows(cx);
        let searching = self.state.as_ref().is_some_and(|s| !s.query().is_empty());
        let empty = if searching {
            t!("search.nothing")
        } else {
            t!("notes.empty")
        };
        let is_empty = rows.is_empty();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(self.top_bar(cx))
            .children(self.error_line())
            .child(div().h(px(1.0)).bg(theme::color(BORDER)))
            .child(
                div()
                    .id("notes-list")
                    .flex_1()
                    .min_h_0()
                    .pb(px(8.0))
                    .overflow_y_scroll()
                    .children(rows)
                    .when(is_empty, |d| {
                        d.child(
                            div()
                                .p(px(14.0))
                                .text_size(px(12.5))
                                .text_color(theme::color(TEXT_DIM))
                                .child(empty),
                        )
                    }),
            )
    }
}

/// A segunda linha: a data curta e a prévia, apagada.
fn second_line(when: String, preview: &str, selected: bool) -> AnyElement {
    let dim = if selected {
        theme::on_selected(TEXT_DIM)
    } else {
        theme::color(TEXT_DIM)
    };
    div()
        .flex()
        .flex_row()
        .gap(px(6.0))
        .text_size(px(12.0))
        .child(div().flex_none().child(when))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(dim)
                .child(plain(preview)),
        )
        .into_any_element()
}

/// O título de uma seção ("Hoje", "Últimos 7 dias", "Novembro").
fn section_title(label: String, first: bool) -> AnyElement {
    div()
        .px(px(18.0))
        .pt(px(if first { 10.0 } else { 16.0 }))
        .pb(px(4.0))
        .text_size(px(13.0))
        .font_weight(FontWeight::BOLD)
        .text_color(theme::color(TEXT))
        .child(label)
        .into_any_element()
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

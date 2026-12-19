//! O cabeçalho da aba de editor: caminho, ● de mudança, a linha de
//! status e os botões (quebra de linha, ver mudanças, comparar com a área
//! de transferência e salvar).

use crate::press::Press as _;
use std::sync::Arc;

use gpui::{
    AnyElement, Context, IntoElement, ParentElement, SharedString, StatefulInteractiveElement,
    Styled, Window, div, px,
};

use super::compare::CompareWith;
use super::tab::{Body, EditorTab, Notice};
use crate::app::theme::color as ui_color;
use crate::app::theme::{BORDER, TEXT, TEXT_DIM};
use crate::notes::style::button;

impl EditorTab {
    /// Cabeçalho: caminho, ●, botões e a linha de status.
    pub(super) fn header(&self, status: String, cx: &mut Context<Self>) -> AnyElement {
        let dot = if self.modified { "● " } else { "" };
        let ready = matches!(self.body, Body::Ready(_));
        let wrap = self.editor().is_some_and(|e| e.read(cx).wraps());
        let mut row = div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .px(px(8.0))
            .py(px(3.0))
            .border_b_1()
            .border_color(ui_color(BORDER))
            .text_size(px(12.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(ui_color(TEXT))
                    .child(SharedString::from(format!(
                        "{dot}{}",
                        crate::path_text::shorten_local(&self.path.to_string_lossy(), 2)
                    ))),
            )
            .child(div().text_color(ui_color(TEXT_DIM)).child(status));
        if ready {
            row = row
                .child(
                    button(
                        "ed-wrap",
                        if wrap {
                            t!("editor.wrap_on")
                        } else {
                            t!("editor.wrap")
                        },
                    )
                    .on_press(cx.listener(|t, _, _, cx| {
                        if let Some(ed) = t.editor() {
                            ed.update(cx, |e, cx| e.set_wrap(!e.wraps(), cx));
                        }
                    })),
                )
                .child(
                    button("ed-diff", t!("editor.view_changes"))
                        .on_press(cx.listener(|t, _, w, cx| t.toggle_diff(w, cx))),
                )
                .child(
                    button("ed-compare", t!("editor.compare"))
                        .tooltip(crate::app::history_tip::text(t!(
                            "editor.compare_clipboard"
                        )))
                        .on_press(cx.listener(|t, _, w, cx| t.compare_clipboard(w, cx))),
                )
                .child(
                    button("ed-save", t!("editor.save"))
                        .on_press(cx.listener(|t, _, w, cx| t.save(false, w, cx))),
                );
        }
        row.into_any_element()
    }

    /// Compara o texto do editor com o que está na área de transferência.
    fn compare_clipboard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = cx
            .read_from_clipboard()
            .and_then(|c| c.text())
            .filter(|t| !t.is_empty());
        let Some(text) = text else {
            self.notice = Some(Notice::Info(t!("editor.diff.clipboard_empty").into()));
            cx.notify();
            return;
        };
        self.compare_with(CompareWith::Text(Arc::from(text)), window, cx);
    }
}

//! A barra de busca/substituir e "ir para linha" do editor na tela
//! (o estado e as ações ficam em `find_bar.rs`).

use crate::press::Press;
use gpui::{Context, Entity, IntoElement, ParentElement, Styled, div, px};

use super::find_bar::Bar;
use super::tab::EditorTab;
use crate::app::theme::color as ui_color;
use crate::app::theme::{BORDER, TEXT_DIM};
use crate::notes::style::button;
use crate::text_edit::TextEditor;

impl EditorTab {
    /// A barra na tela.
    pub(super) fn bar_view(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let row = || {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .px(px(8.0))
                .py(px(4.0))
                .border_b_1()
                .border_color(ui_color(BORDER))
        };
        let el = match self.bar.as_ref()? {
            Bar::Goto(f) => row()
                .child(div().w(px(220.0)).child(f.clone()))
                .child(dim(t!("editor.find.keys"))),
            Bar::Find {
                query,
                replace,
                matches,
                current,
                case,
            } => {
                let count = match (matches.len(), current) {
                    (0, _) => t!("editor.find.nothing").to_owned(),
                    (n, Some(c)) => t!("find.counter", current = c + 1, total = n),
                    (n, None) => format!("{n}"),
                };
                let case_label = if *case { "Aa ✓" } else { "Aa" };
                let top = row()
                    .child(div().w(px(260.0)).child(query.clone()))
                    .child(dim(count))
                    .child(
                        button("find-prev", "↑")
                            .on_press(cx.listener(|t, _, w, cx| t.find_step(-1, w, cx))),
                    )
                    .child(
                        button("find-next", "↓")
                            .on_press(cx.listener(|t, _, w, cx| t.find_step(1, w, cx))),
                    )
                    .child(
                        button("find-case", case_label).on_press(cx.listener(|t, _, _, cx| {
                            if let Some(Bar::Find { case, .. }) = &mut t.bar {
                                *case = !*case;
                            }
                            t.refresh_find(cx);
                        })),
                    )
                    .child(
                        button("find-close", "✕")
                            .on_press(cx.listener(|t, _, w, cx| t.close_bar(w, cx))),
                    );
                match replace {
                    Some(r) => self.replace_row(top, r, cx),
                    None => top,
                }
            }
        };
        Some(el.into_any_element())
    }

    fn replace_row(
        &self,
        top: gpui::Div,
        r: &Entity<TextEditor>,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        top.child(div().w(px(200.0)).child(r.clone()))
            .child(
                button("find-replace", t!("editor.find.replace"))
                    .on_press(cx.listener(|t, _, w, cx| t.replace_one(w, cx))),
            )
            .child(
                button("find-replace-all", t!("editor.find.all"))
                    .on_press(cx.listener(|t, _, w, cx| t.replace_all(w, cx))),
            )
    }
}

fn dim(text: impl Into<gpui::SharedString>) -> gpui::Div {
    div()
        .text_size(px(11.5))
        .text_color(ui_color(TEXT_DIM))
        .child(text.into())
}

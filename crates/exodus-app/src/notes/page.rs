//! Tela da nota: cabeçalho (voltar, título, renomear, prévia, apagar), o
//! aviso de conflito e o editor (ou a prévia).

use crate::press::Press;
use exodus_core::notes::Resolution;
use gpui::{
    AnyElement, AppContext, Context, Entity, Focusable as _, InteractiveElement, IntoElement,
    ParentElement, Render, StatefulInteractiveElement, Styled, Window, div, px,
};

use super::preview_view;
use super::style::{self, button};
use super::view::{NotesView, Screen};
use crate::app::theme::color as ui_color;
use crate::app::theme::{BORDER, TEXT_DIM};
use crate::text_edit::highlight::Plain;
use crate::text_edit::{EditorEvent, TextEditor};

/// Fundo do aviso de conflito (laranja escuro, opaco).
const CONFLICT_BG: u32 = 0x3a28_10ff;

impl NotesView {
    fn title(&self) -> String {
        let Some(state) = self.state.as_ref() else {
            return String::new();
        };
        let id = state.current_id().unwrap_or_default();
        state
            .notes()
            .iter()
            .find(|n| n.id == id)
            .map_or_else(|| id.to_owned(), |n| n.title.clone())
    }

    /// Campo de renomear com o título atual.
    fn start_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let title = self.title();
        let field_style = style::field(t!("notes.name"));
        let field = cx.new(|cx| {
            let mut e = TextEditor::new(&title, field_style, Box::new(Plain), cx);
            e.select_all_text();
            e
        });
        let sub = cx.subscribe_in(&field, window, Self::on_rename);
        self.rename_sub = Some(sub);
        window.focus(&field.focus_handle(cx), cx);
        self.rename = Some(field);
        cx.notify();
    }

    fn on_rename(
        &mut self,
        field: &Entity<TextEditor>,
        e: &EditorEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match e {
            EditorEvent::Submit => self.commit_rename(&field.read(cx).text(), window, cx),
            EditorEvent::Escape => self.cancel_rename(window, cx),
            EditorEvent::Changed => {}
        }
    }

    fn commit_rename(&mut self, title: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(state), false) = (self.state.as_mut(), title.trim().is_empty()) else {
            return self.cancel_rename(window, cx);
        };
        let Some(id) = state.current_id().map(str::to_owned) else {
            return;
        };
        let renamed = state.rename(&id, title.trim());
        if let Some((_, Some(text))) = self.report(renamed) {
            self.editor.update(cx, |e, cx| e.set_text(&text, cx));
        }
        self.cancel_rename(window, cx);
    }

    fn cancel_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.rename = None;
        self.rename_sub = None;
        window.focus(&self.editor.focus_handle(cx), cx);
        cx.notify();
    }

    fn delete_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.state.as_mut() else {
            return;
        };
        if let Some(id) = state.current_id().map(str::to_owned) {
            let deleted = state.delete(&id);
            self.report(deleted);
        }
        self.confirm_delete = false;
        self.back(window, cx);
    }

    fn header(&self, cx: &mut Context<Self>) -> AnyElement {
        let title: AnyElement = match &self.rename {
            Some(field) => div()
                .flex_1()
                .h(px(26.0))
                .rounded(px(6.0))
                .overflow_hidden()
                .child(field.clone())
                .into_any_element(),
            None => div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(13.0))
                .child(self.title())
                .into_any_element(),
        };
        let mode = if self.preview.is_some() {
            t!("notes.edit")
        } else {
            t!("notes.preview")
        };
        div()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(4.0))
            .px(px(6.0))
            .py(px(5.0))
            .child(button("note-back", "‹").on_press(cx.listener(|v, _, w, cx| v.back(w, cx))))
            .child(title)
            .child(
                button("note-mode", mode)
                    .on_press(cx.listener(|v, _, w, cx| v.toggle_preview(w, cx))),
            )
            .child(
                button("note-rename", t!("notes.rename"))
                    .on_press(cx.listener(|v, _, w, cx| v.start_rename(w, cx))),
            )
            .child(
                button("note-delete", t!("git.delete")).on_press(cx.listener(|v, _, _, cx| {
                    v.confirm_delete = true;
                    cx.notify();
                })),
            )
            .into_any_element()
    }

    fn banner(&self, text: &'static str, buttons: Vec<AnyElement>) -> AnyElement {
        div()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .px(px(10.0))
            .py(px(6.0))
            .bg(ui_color(CONFLICT_BG))
            .text_size(px(12.0))
            .child(div().flex_1().child(text))
            .children(buttons)
            .into_any_element()
    }

    fn note_screen(&self, cx: &mut Context<Self>) -> AnyElement {
        let confirm = self.confirm_delete.then(|| {
            let yes = button("del-yes", t!("git.delete"))
                .on_press(cx.listener(|v, _, w, cx| v.delete_current(w, cx)))
                .into_any_element();
            let no = button("del-no", t!("notes.cancel"))
                .on_press(cx.listener(|v, _, _, cx| {
                    v.confirm_delete = false;
                    cx.notify();
                }))
                .into_any_element();
            self.banner(t!("notes.ask_trash"), vec![yes, no])
        });
        let conflict = self.conflict.then(|| {
            let mine = button("keep-mine", t!("notes.keep_mine"))
                .on_press(cx.listener(|v, _, _, cx| v.resolve(Resolution::KeepMine, cx)))
                .into_any_element();
            let disk = button("use-disk", t!("notes.use_disk"))
                .on_press(cx.listener(|v, _, _, cx| v.resolve(Resolution::UseDisk, cx)))
                .into_any_element();
            self.banner(t!("notes.disk_changed"), vec![mine, disk])
        });
        let body = match &self.preview {
            Some(blocks) => div()
                .id("note-preview")
                .size_full()
                .overflow_y_scroll()
                .child(preview_view::render(blocks, &self.mono))
                .into_any_element(),
            None => div()
                .size_full()
                .child(self.editor.clone())
                .into_any_element(),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(self.header(cx))
            .children(self.error_line())
            .children(confirm)
            .children(conflict)
            .child(div().h(px(1.0)).bg(ui_color(BORDER)))
            .child(div().flex_1().min_h_0().child(body))
            .into_any_element()
    }
}

impl Render for NotesView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match (self.state.is_some(), self.screen) {
            (false, _) => div()
                .p(px(14.0))
                .text_size(px(12.5))
                .text_color(ui_color(TEXT_DIM))
                .children(self.error.clone())
                .into_any_element(),
            (true, Screen::List) => self.list_screen(cx),
            (true, Screen::Note) => self.note_screen(cx),
        };
        div()
            .id("notes")
            .track_focus(&self.focus)
            .size_full()
            .child(body)
    }
}

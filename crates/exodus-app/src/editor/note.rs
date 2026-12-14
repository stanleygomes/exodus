//! Modo nota da aba de editor (DESIGN.md § Notas): o arquivo da pasta das
//! notas abre como documento, no jeito do Apple Notes. Fonte da interface
//! maior, coluna centralizada, sem números de linha nem cabeçalho de
//! caminho: no topo só a data (clicar alterna editada/criada). Salva
//! sozinho depois de uma pausa (sem ●), e o título da aba é a primeira
//! linha. Mudança de fora, conflito e busca são os do editor.

use std::time::SystemTime;

use exodus_core::notes::{AUTOSAVE_DELAY, title_of};
use gpui::{
    AnyElement, Context, Entity, InteractiveElement, IntoElement, ParentElement, Styled, Task, div,
    px,
};

use super::tab::{EditorTab, Notice, TabEvent};
use crate::app::theme::UI_FONT;
use crate::notes::dates;
use crate::press::Press as _;
use crate::settings::themes::{TermTheme, to_u32};
use crate::text_edit::{EditorStyle, TextEditor, rgba_color};

/// Largura máxima do texto (linhas longas cansam a leitura).
const COLUMN_MAX: f32 = 760.0;

/// O estado do modo nota.
#[derive(Default)]
pub struct NoteMeta {
    created: Option<SystemTime>,
    edited: Option<SystemTime>,
    /// O topo mostra a data de criação (senão a da última edição).
    show_created: bool,
    /// O autosave esperando a pausa (a edição nova reinicia).
    save: Option<Task<()>>,
    /// O título avisado à casca por último.
    title: Option<String>,
}

impl EditorTab {
    /// Liga o modo nota (antes do texto chegar).
    pub fn make_note(&mut self) {
        self.note = Some(NoteMeta::default());
    }

    /// É uma nota?
    #[must_use]
    pub const fn is_note(&self) -> bool {
        self.note.is_some()
    }

    /// O estilo do editor: o de nota ou o de código.
    pub(super) fn style_for(&self, theme: &TermTheme) -> EditorStyle {
        if self.note.is_some() {
            note_style(theme)
        } else {
            super::style::code_style(&self.mono, theme, self.lang)
        }
    }

    /// O texto chegou: data de criação e de edição e o título.
    pub(super) fn note_loaded(&mut self, cx: &mut Context<Self>) {
        if self.note.is_some() {
            self.read_dates();
            self.sync_title(cx);
        }
    }

    /// O texto mudou: salva depois da pausa.
    pub(super) fn note_changed(&mut self, cx: &mut Context<Self>) {
        let Some(meta) = self.note.as_mut() else {
            return;
        };
        meta.save = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(AUTOSAVE_DELAY).await;
            let _ = this.update(cx, |t, cx| t.autosave(cx));
        }));
    }

    /// Salva se há o que salvar e nenhum aviso pedindo decisão (mudou no
    /// disco, conflito: quem resolve é o usuário).
    fn autosave(&mut self, cx: &mut Context<Self>) {
        let waiting = matches!(
            self.notice,
            Some(Notice::DiskChanged | Notice::SaveConflict | Notice::AskClose)
        );
        if !self.modified || waiting {
            return;
        }
        if self.write(false, cx) {
            self.read_dates();
            self.sync_title(cx);
        }
    }

    /// Salva agora se mudou (fechar o app); `false` se não gravou.
    pub fn flush_note(&mut self, cx: &mut Context<Self>) -> bool {
        !self.modified || self.write(false, cx)
    }

    /// Fechar a nota: salva e fecha; se não gravou (conflito, erro), o
    /// aviso fica na aba e ela não fecha.
    pub(super) fn close_note(&mut self, cx: &mut Context<Self>) {
        if self.flush_note(cx) {
            cx.emit(TabEvent::Close);
        }
    }

    fn read_dates(&mut self) {
        let meta = std::fs::metadata(&self.path).ok();
        if let Some(note) = self.note.as_mut() {
            note.created = meta.as_ref().and_then(|m| m.created().ok());
            note.edited = meta.as_ref().and_then(|m| m.modified().ok());
        }
    }

    /// Avisa a casca se a primeira linha (o título) mudou.
    fn sync_title(&mut self, cx: &mut Context<Self>) {
        let Some(ed) = self.editor() else { return };
        let title =
            title_of(&ed.read(cx).text()).unwrap_or_else(|| t!("notes.untitled").to_owned());
        let Some(note) = self.note.as_mut() else {
            return;
        };
        if note.title.as_deref() != Some(title.as_str()) {
            note.title = Some(title.clone());
            cx.emit(TabEvent::Title(title));
        }
    }

    /// O topo da nota: a data, centralizada e apagada (clicar alterna
    /// editada/criada).
    pub(super) fn note_header(&self, theme: &TermTheme, cx: &mut Context<Self>) -> AnyElement {
        let meta = self.note.as_ref();
        let created = meta.is_some_and(|m| m.show_created);
        let when = meta.and_then(|m| if created { m.created } else { m.edited });
        let text = when.map_or_else(String::new, |t| {
            let date = dates::long(dates::local(t));
            if created {
                t!("notes.created", date = date)
            } else {
                t!("notes.edited", date = date)
            }
        });
        let fg = to_u32(theme.foreground);
        div()
            .id("note-date")
            .flex_none()
            .flex()
            .justify_center()
            .pt(px(14.0))
            .pb(px(6.0))
            .text_size(px(12.0))
            .text_color(rgba_color((fg << 8) | 0x80))
            .on_press(cx.listener(|t, _, _, cx| {
                if let Some(m) = t.note.as_mut() {
                    m.show_created = !m.show_created;
                }
                cx.notify();
            }))
            .child(text)
            .into_any_element()
    }
}

/// O editor numa coluna centralizada.
pub(super) fn column(ed: Entity<TextEditor>) -> AnyElement {
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_row()
        .justify_center()
        .child(
            div()
                .h_full()
                .w_full()
                .max_w(px(COLUMN_MAX))
                .px(px(24.0))
                .child(ed),
        )
        .into_any_element()
}

/// O editor de nota no tema do terminal: fonte da interface, maior, com
/// quebra de linha e sem nada de código.
fn note_style(theme: &TermTheme) -> EditorStyle {
    let fg = to_u32(theme.foreground);
    let rgba = |rgb: u32, a: u32| (rgb << 8) | a;
    EditorStyle {
        font_family: UI_FONT.into(),
        font_size: 15.0,
        line_height: 24.0,
        padding: 8.0,
        background: rgba(to_u32(theme.background), 0xff),
        text: rgba(fg, 0xff),
        caret: theme
            .cursor
            .map_or(rgba(fg, 0xff), |c| rgba(to_u32(c), 0xff)),
        selection: theme
            .color(4)
            .map_or(rgba(fg, 0x40), |c| rgba(to_u32(c), 0x55)),
        placeholder: Some(t!("notes.placeholder").into()),
        placeholder_color: rgba(fg, 0x60),
        indent: "  ",
        single_line: false,
        code: None,
    }
}

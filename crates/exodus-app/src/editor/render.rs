//! O desenho da aba de editor: cabeçalho,
//! avisos, barra de busca e o corpo (editor, diff ou mensagem).

use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, Render, SharedString, Styled, Window,
    div, px,
};

use super::style;
use super::tab::{Body, EditorTab};
use crate::text_edit::rgba_color;

impl Render for EditorTab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = style::active_theme(cx);
        self.follow_theme(&theme, cx);
        let bg = rgba_color((crate::settings::themes::to_u32(theme.background) << 8) | 0xff);
        let body = match (&self.diff, &self.body) {
            (Some(_), _) => self.diff_body(window, cx),
            (None, Body::Ready(ed)) if self.md.on => {
                let m = ed.read(cx).model();
                let version = m.version();
                self.md.render(version, || m.buffer().text(), &self.mono)
            }
            (None, Body::Ready(ed)) => div()
                .flex_1()
                .min_h_0()
                .child(ed.clone())
                .into_any_element(),
            (None, Body::Image) => super::image::image_body(&self.path),
            (None, Body::Loading) => message(t!("editor.opening")).into_any_element(),
            (None, Body::Message(m)) => message(m.clone()).into_any_element(),
        };
        let header = self.header(cx);
        div()
            .id("editor-tab")
            .key_context("EditorTab")
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::on_key))
            .size_full()
            .flex()
            .flex_col()
            .bg(bg)
            .child(header)
            .children(self.notice_bar(cx))
            .children(self.bar_view(cx))
            .child(body)
            .child(self.status_bar(cx))
    }
}

fn message(text: impl Into<SharedString>) -> gpui::Div {
    div()
        .flex_1()
        .flex()
        .items_center()
        .justify_center()
        .p(px(24.0))
        .text_size(px(13.0))
        .text_color(crate::app::theme::color(crate::app::theme::TEXT_DIM))
        .child(text.into())
}

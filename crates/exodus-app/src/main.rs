//! Exodus: client desktop do Rex para Linux (GPUI).

use gpui::{
    App, Bounds, Context, TitlebarOptions, Window, WindowBounds, WindowOptions, div, prelude::*,
    px, rgb, size,
};

/// Fundo escuro da janela (provisório até o tema do `docs/DESIGN.md`).
const BACKGROUND: u32 = 0x0e0e10;

/// Janela raiz, vazia por enquanto.
struct Root;

impl Render for Root {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().bg(rgb(BACKGROUND))
    }
}

/// Abre a janela principal. Erro ao abrir fica no log, sem derrubar o app.
fn open_window(cx: &mut App) {
    let bounds = Bounds::centered(None, size(px(1000.0), px(640.0)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some("Exodus".into()),
            ..Default::default()
        }),
        app_id: Some("exodus".into()),
        ..Default::default()
    };
    cx.open_window(options, |_, cx| cx.new(|_| Root))
        .detach_and_log_err(cx);
}

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        open_window(cx);
        cx.activate(true);
    });
}

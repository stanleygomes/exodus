//! Janela principal: fundo escuro e o terminal como cartão inset
//! (DESIGN.md "Janela principal"). O M5 põe a lateral à esquerda do
//! cartão sem mexer no terminal.

use gpui::{
    App, AppContext, Bounds, Context, Entity, Focusable, IntoElement, ParentElement, Render,
    SharedString, Styled, TaskExt, TitlebarOptions, Window, WindowBounds, WindowOptions, div, px,
    rgb, rgba, size,
};

use crate::connection::Pick;
use crate::terminal_view::font::TermFont;
use crate::terminal_view::{Status, TerminalView};

/// Fundo da janela (token "fundo janela", escuro).
const WINDOW_BG: u32 = 0x0016_171b;
/// Margem do cartão até a borda da janela.
const CARD_MARGIN: f32 = 8.0;
/// Raio do cartão.
const CARD_RADIUS: f32 = 10.0;
/// Borda sutil do cartão (branco 8%).
const CARD_BORDER: u32 = 0xffff_ff14;
/// Texto secundário (branco 45%).
const TEXT_DIM: u32 = 0xffff_ff73;
/// Texto do cabeçalho.
const TEXT: u32 = 0xe6e6_e8ff;

/// O que a janela mostra.
pub struct Root {
    terminal: Entity<TerminalView>,
    /// Último título posto na janela (evita chamar o compositor à toa).
    window_title: SharedString,
}

impl Root {
    fn header(&self, cx: &App) -> impl IntoElement + use<> {
        let view = self.terminal.read(cx);
        let title: SharedString = if view.title().is_empty() {
            "terminal".into()
        } else {
            view.title().clone()
        };
        let status = match view.status() {
            Status::Connecting => Some("conectando…".to_owned()),
            Status::Reconnecting => Some("reconectando…".to_owned()),
            Status::Exited(code) => Some(format!("saiu ({code})")),
            Status::Closed(why) => Some(why.clone()),
            Status::Live => None,
        };
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .h(px(30.0))
            .px(px(12.0))
            .text_size(px(12.5))
            .child(div().text_color(rgba(TEXT)).truncate().child(title))
            .children(status.map(|s| div().text_color(rgba(TEXT_DIM)).child(s)))
    }
}

impl Render for Root {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = self.terminal.read(cx).title().clone();
        if title != self.window_title && !title.is_empty() {
            window.set_window_title(&format!("{title} — Exodus"));
            self.window_title = title;
        }
        div()
            .size_full()
            .bg(rgb(WINDOW_BG))
            .p(px(CARD_MARGIN))
            .child(
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .rounded(px(CARD_RADIUS))
                    .border_1()
                    .border_color(rgba(CARD_BORDER))
                    .overflow_hidden()
                    .bg(rgb(0x0010_1114))
                    .child(self.header(cx))
                    .child(div().flex_1().min_h_0().child(self.terminal.clone())),
            )
    }
}

/// Abre a janela com um terminal. Erro ao abrir fica no log.
pub fn open_window(endpoint: exodus_proto::Endpoint, pick: Pick, font: TermFont, cx: &mut App) {
    let bounds = Bounds::centered(None, size(px(1000.0), px(640.0)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some("Exodus".into()),
            ..Default::default()
        }),
        app_id: Some("dev.exodus.Exodus".into()),
        ..Default::default()
    };
    let opened = cx.open_window(options, move |window, cx| {
        let terminal = cx.new(
            |cx| match TerminalView::new(endpoint, pick, font, window, cx) {
                Ok(view) => view,
                Err(e) => {
                    tracing::error!(error = %e, "terminal não criou");
                    std::process::exit(1)
                }
            },
        );
        let root = cx.new(|cx| {
            cx.observe(&terminal, |_, _, cx| cx.notify()).detach();
            Root {
                terminal: terminal.clone(),
                window_title: SharedString::default(),
            }
        });
        window.focus(&terminal.focus_handle(cx), cx);
        root
    });
    opened.detach_and_log_err(cx);
}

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
    /// O terminal, ou o erro que impediu de criá-lo (fica no cartão).
    terminal: Result<Entity<TerminalView>, SharedString>,
    /// Último título posto na janela (evita chamar o compositor à toa).
    window_title: SharedString,
}

impl Root {
    fn title(&self, cx: &App) -> SharedString {
        match &self.terminal {
            Ok(t) if !t.read(cx).title().is_empty() => t.read(cx).title().clone(),
            _ => "terminal".into(),
        }
    }

    fn status(&self, cx: &App) -> Option<String> {
        let view = match &self.terminal {
            Ok(t) => t.read(cx),
            Err(e) => return Some(format!("terminal não abriu: {e}")),
        };
        match view.status() {
            Status::Connecting => Some("conectando…".to_owned()),
            Status::Reconnecting => Some("reconectando…".to_owned()),
            Status::Exited(code) => Some(format!("saiu ({code})")),
            Status::Closed(why) => Some(why.clone()),
            Status::Live => None,
        }
    }

    fn header(&self, cx: &App) -> impl IntoElement + use<> {
        let (title, status) = (self.title(cx), self.status(cx));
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
        let title = match &self.terminal {
            Ok(t) => t.read(cx).title().clone(),
            Err(_) => SharedString::default(),
        };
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
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .children(self.terminal.as_ref().ok().cloned()),
                    ),
            )
    }
}

/// Abre a janela com um terminal. Erro ao abrir fica no log.
pub fn open_window(endpoint: exodus_proto::Endpoint, pick: Pick, font: TermFont, cx: &mut App) {
    let bounds = Bounds::centered(None, window_size(), cx);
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
        let terminal = new_terminal(endpoint, pick, font, window, cx);
        let root = cx.new(|cx| {
            if let Ok(t) = &terminal {
                cx.observe(t, |_, _, cx| cx.notify()).detach();
            }
            Root {
                terminal: terminal.clone(),
                window_title: SharedString::default(),
            }
        });
        if let Ok(t) = &terminal {
            window.focus(&t.focus_handle(cx), cx);
            if let Some(cfg) = crate::bench::Config::from_env() {
                crate::bench::start(cfg, t, window.window_handle(), cx);
            }
        }
        root
    });
    opened.detach_and_log_err(cx);
}

/// Cria a vista do terminal; erro (o motor não iniciou) vira texto para o
/// cartão em vez de fechar o app.
fn new_terminal(
    endpoint: exodus_proto::Endpoint,
    pick: Pick,
    font: TermFont,
    window: &mut Window,
    cx: &mut App,
) -> Result<Entity<TerminalView>, SharedString> {
    match TerminalView::new_term() {
        Ok(term) => Ok(cx.new(|cx| TerminalView::new(term, endpoint, pick, font, window, cx))),
        Err(e) => {
            tracing::error!(error = %e, "terminal não criou");
            Err(format!("{e:#}").into())
        }
    }
}

/// Tamanho inicial; no modo benchmark, o da grade alvo (ultrawide).
fn window_size() -> gpui::Size<gpui::Pixels> {
    match crate::bench::Config::from_env() {
        Some(_) => crate::bench::window_size(),
        None => size(px(1000.0), px(640.0)),
    }
}

//! Um terminal na tela: estado (`Term` + conexão), desenho e entrada.
//!
//! O `Term` é `!Send`: vive aqui, na thread da UI. A rede chega por canais
//! do `exodus-proto` (tarefas em `link.rs`); a tela só redesenha quando o
//! terminal mudou (`cx.notify`), então parado não gasta CPU.

mod cache;
mod element;
pub mod font;
mod ime;
mod input;
/// Payloads de mouse e roda do `block.event` (públicos para os testes).
pub mod input_payloads {
    pub use super::input::{mouse_payload, wheel_payload};
}
pub mod keys;
mod link;
pub mod metrics;
pub mod runs;
pub mod selection;

use exodus_proto::{Control, DataEvent};
use exodus_term::Term;
use gpui::{
    App, Context, FocusHandle, Focusable, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, Styled, Task, Window, div,
};

use crate::connection::{Applied, Pick, Target, apply};
use crate::trace::FrameStats;
use element::{RenderCache, TerminalElement};
use font::TermFont;
use metrics::CellSize;
use selection::Drag;

/// Scrollback local, em bytes.
const SCROLLBACK: usize = 10 * 1024 * 1024;

/// Estado da conexão, para o cabeçalho.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// Abrindo a primeira conexão.
    Connecting,
    /// Recebendo o terminal.
    Live,
    /// Caiu; tentando de novo.
    Reconnecting,
    /// O programa saiu (código).
    Exited(i32),
    /// O bloco fechou ou deu erro sem volta.
    Closed(String),
}

/// Conexão ativa: control + o terminal escolhido.
#[derive(Clone, Debug)]
pub struct Link {
    /// Control do server.
    pub control: Control,
    /// Sessão e bloco.
    pub target: Target,
}

/// A vista de um terminal.
pub struct TerminalView {
    term: Term,
    link: Option<Link>,
    endpoint: exodus_proto::Endpoint,
    pick: Pick,
    status: Status,
    title: SharedString,
    font: TermFont,
    cell: Option<CellSize>,
    cache: RenderCache,
    /// Grade que cabe na janela (calculada no desenho).
    fit: Option<(u16, u16)>,
    /// Último tamanho pedido ao servidor.
    requested: Option<(u16, u16)>,
    resize_task: Option<Task<()>>,
    drag: Option<Drag>,
    focus: FocusHandle,
    stats: FrameStats,
    /// Sobe a cada stream novo: tarefa de stream antigo para sozinha.
    generation: u64,
    tasks: Vec<Task<()>>,
    /// Texto em composição no IME.
    preedit: Option<String>,
    /// Fração de linha acumulada da rolagem (touchpad).
    scroll_rest: f32,
    /// Escala da tela (pixels físicos por lógico).
    scale: f32,
}

impl TerminalView {
    /// Cria a vista e começa a conectar.
    pub fn new(
        endpoint: exodus_proto::Endpoint,
        pick: Pick,
        font: TermFont,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<Self> {
        let focus = cx.focus_handle();
        let activation = cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.take_ownership(cx);
            }
        });
        let focus_sub = cx.on_focus(&focus, window, |this, _, cx| this.take_ownership(cx));
        let mut view = Self {
            term: Term::new(80, 24, SCROLLBACK)?,
            link: None,
            endpoint,
            pick,
            status: Status::Connecting,
            title: SharedString::default(),
            font,
            cell: None,
            cache: RenderCache::default(),
            fit: None,
            requested: None,
            resize_task: None,
            drag: None,
            focus,
            stats: FrameStats::default(),
            generation: 0,
            tasks: Vec::new(),
            preedit: None,
            scroll_rest: 0.0,
            scale: 1.0,
        };
        activation.detach();
        focus_sub.detach();
        view.start(cx);
        Ok(view)
    }

    /// Título do terminal (OSC 0/2 ou `title_changed`).
    #[must_use]
    pub fn title(&self) -> &SharedString {
        &self.title
    }

    /// Estado da conexão.
    #[must_use]
    pub const fn status(&self) -> &Status {
        &self.status
    }

    /// Aplica um lote de eventos do stream, na ordem. `false` = reabrir.
    fn apply_batch(&mut self, batch: Vec<DataEvent>, cx: &mut Context<Self>) -> bool {
        let started = std::time::Instant::now();
        let events = batch.len();
        let mut ok = true;
        for event in batch {
            ok &= self.apply_one(event, cx);
        }
        self.pull_term_events();
        tracing::trace!(events, us = started.elapsed().as_micros(), "lote aplicado");
        cx.notify();
        ok
    }

    /// Um evento; `false` = o stream precisa ser reaberto.
    fn apply_one(&mut self, event: DataEvent, cx: &mut Context<Self>) -> bool {
        match apply(&mut self.term, event) {
            Ok(Applied::Exit(code)) => self.status = Status::Exited(code),
            Ok(Applied::Snapshot) => self.status = Status::Live,
            Ok(Applied::Resync) => return false,
            Ok(Applied::Size { .. }) => self.after_server_resize(cx),
            Ok(_) => {}
            Err(e) => {
                tracing::warn!(error = %e, "evento do stream recusado pelo terminal");
                return false;
            }
        }
        true
    }

    fn pull_term_events(&mut self) {
        for event in self.term.take_events() {
            if let exodus_term::TermEvent::Title(t) = event {
                self.title = t.into();
            }
        }
    }

    /// O servidor mudou o tamanho (talvez outro dono): esquece o pedido
    /// para pedir de novo se a janela for de outro tamanho e formos donos.
    fn after_server_resize(&mut self, _cx: &mut Context<Self>) {
        if let Ok(size) = self.term.size()
            && Some(size) != self.requested
        {
            self.requested = None;
        }
    }

    fn set_status(&mut self, status: Status, cx: &mut Context<Self>) {
        if self.status != status {
            self.status = status;
            cx.notify();
        }
    }
}

impl Focusable for TerminalView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for TerminalView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let bg = self.cache.background();
        div()
            .id("terminal")
            .key_context("Terminal")
            .track_focus(&self.focus)
            .size_full()
            .bg(bg)
            .cursor(gpui::CursorStyle::IBeam)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_down(gpui::MouseButton::Left, cx.listener(Self::on_left_down))
            .on_mouse_down(gpui::MouseButton::Right, cx.listener(Self::on_other_down))
            .on_mouse_down(gpui::MouseButton::Middle, cx.listener(Self::on_other_down))
            .on_mouse_up(gpui::MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up(gpui::MouseButton::Right, cx.listener(Self::on_mouse_up))
            .on_mouse_up(gpui::MouseButton::Middle, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(gpui::MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_scroll(cx.listener(Self::on_scroll))
            .child(TerminalElement::new(cx.entity()))
    }
}

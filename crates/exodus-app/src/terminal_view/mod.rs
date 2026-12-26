//! Um terminal na tela: estado (`Term` + conexão), desenho e entrada.
//! O `Term` é `!Send`: vive aqui, na thread da UI. A rede chega por canais
//! do `exodus-proto` (tarefas em `link.rs`); a tela só redesenha quando o
//! terminal mudou (`cx.notify`), então parado não gasta CPU.

mod autoscroll;
mod bench_hooks;
mod blink;
mod cache;
mod control;
mod drop;
mod element;
pub mod find;
pub mod font;
mod hit;
mod hub;
mod ime;
mod input;
/// Payloads de mouse e roda do `block.event` (públicos para os testes).
pub mod input_payloads {
    pub use super::input::{mouse_payload, wheel_payload};
}
pub mod keys;
mod link;
mod look;
pub mod metrics;
mod paint;
pub mod paste;
mod paste_image;
pub mod path_hover;
pub mod resize;
mod retry;
pub mod runs;
pub mod selection;
mod selection_menu;
mod status;
mod upload;
pub use upload::{UploadFailed, UploadFailure};

use exodus_proto::{Control, DataEvent, KeyInput};
use exodus_term::Term;
use gpui::{
    App, Context, FocusHandle, Focusable, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, Styled, Task, Window, div, px,
};

use crate::connection::{Applied, Pick, Target, apply};
use crate::probe::Probe;
use crate::trace::FrameStats;
use element::{RenderCache, TerminalElement};
use font::TermFont;
use metrics::CellSize;
use resize::ResizeState;
use retry::{Backoff, Bounded, MAX_PENDING_KEYS};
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
    /// Código do último `child_exited`: fica mesmo quando o stream fecha
    /// depois (o estado vira `Closed`).
    exited: Option<i32>,
    title: SharedString,
    font: TermFont,
    cell: Option<CellSize>,
    cache: RenderCache,
    /// Grade que cabe na janela (calculada no desenho).
    fit: Option<(u16, u16)>,
    /// Dono do bloco e debounce do `terminal.resize`.
    resize: ResizeState,
    resize_task: Option<Task<()>>,
    drag: Option<Drag>,
    autoscroll: Option<Task<()>>,
    focus: FocusHandle,
    stats: FrameStats,
    probe: Probe,
    /// Tempo de thread da UI gasto aplicando lotes desde o último
    /// [`TerminalView::take_busy`].
    busy: std::time::Duration,
    /// Sobe a cada stream novo: tarefa de stream antigo para sozinha.
    generation: u64,
    /// Falhas seguidas do stream (recuo e desistência).
    backoff: Backoff,
    /// Conectar ou reconectar o control.
    connect_task: Option<Task<()>>,
    /// Eventos do control atual.
    control_task: Option<Task<()>>,
    /// Stream atual (trocar descarta o anterior).
    stream_task: Option<Task<()>>,
    /// Teclas digitadas enquanto o control volta.
    pending_keys: Bounded<KeyInput>,
    /// A janela está ativa.
    active: bool,
    /// O terminal tem o foco do teclado.
    focused: bool,
    /// Painel na tela (aba ativa): vira dono do tamanho mesmo sem foco.
    shown: bool,
    /// Texto em composição no IME.
    preedit: Option<String>,
    /// Cursor piscante (timer só com foco).
    blink: blink::Blink,
    /// Fração de linha acumulada da rolagem (touchpad).
    scroll_rest: f32,
    /// Idem, da roda repassada ao programa.
    wheel_rest: f32,
    /// Última célula mandada num `motion` do mouse.
    last_motion: Option<exodus_term::GridPos>,
    /// Escala da tela (pixels físicos por lógico).
    scale: f32,
    /// O control é de outro dono (a casca): eventos chegam por
    /// [`Self::hub_event`] e a reconexão é dele (`hub.rs`).
    shared: Option<Target>,
    /// Barra de busca (Ctrl+Shift+F).
    find: find::Find,
    /// Tema do config (o do client vence o que vem no stream).
    theme: Option<exodus_term::Theme>,
    /// Caminho sublinhado (Ctrl) e o menu do caminho.
    paths: path_hover::PathHover,
}

/// O stream voltou a dar trabalho à thread da UI depois de um
/// [`TerminalView::take_busy`] (a casca volta a medir as abas escondidas).
#[derive(Debug, Clone, Copy)]
pub struct Busy;

impl gpui::EventEmitter<Busy> for TerminalView {}

/// O estado da conexão mudou ([`TerminalView::status`]): a lateral mostra
/// o problema na linha da aba.
#[derive(Debug, Clone, Copy)]
pub struct StatusChanged;

impl gpui::EventEmitter<StatusChanged> for TerminalView {}

impl TerminalView {
    /// O motor do terminal (pode falhar ao alocar); crie antes da vista.
    pub fn new_term() -> anyhow::Result<Term> {
        Ok(Term::new(80, 24, SCROLLBACK)?)
    }

    /// Cria a vista sobre `term` (de [`Self::new_term`]) e começa a conectar.
    pub fn new(
        term: Term,
        endpoint: exodus_proto::Endpoint,
        pick: Pick,
        font: TermFont,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut view = Self::build(term, endpoint, pick, font, window, cx);
        view.start(cx);
        view
    }

    /// A vista sem conexão (quem chama conecta).
    fn build(
        term: Term,
        endpoint: exodus_proto::Endpoint,
        pick: Pick,
        font: TermFont,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        Self::watch_focus(&focus, window, cx);
        let mut view = Self {
            term,
            link: None,
            endpoint,
            pick,
            status: Status::Connecting,
            exited: None,
            title: SharedString::default(),
            font,
            cell: None,
            cache: RenderCache::default(),
            fit: None,
            resize: ResizeState::default(),
            resize_task: None,
            drag: None,
            autoscroll: None,
            focus,
            stats: FrameStats::default(),
            probe: Probe::default(),
            busy: std::time::Duration::ZERO,
            generation: 0,
            backoff: Backoff::default(),
            connect_task: None,
            control_task: None,
            stream_task: None,
            pending_keys: Bounded::new(MAX_PENDING_KEYS),
            active: window.is_window_active(),
            focused: false,
            shown: false,
            preedit: None,
            blink: blink::Blink::default(),
            scroll_rest: 0.0,
            wheel_rest: 0.0,
            last_motion: None,
            scale: 1.0,
            shared: None,
            find: find::Find::default(),
            theme: None,
            paths: path_hover::PathHover::default(),
        };
        view.adopt_active_look(cx);
        view
    }

    /// Janela ativa, foco e perda de foco: dono do tamanho e cursor.
    fn watch_focus(focus: &FocusHandle, window: &mut Window, cx: &mut Context<Self>) {
        cx.observe_window_activation(window, |this, window, cx| {
            this.active = window.is_window_active();
            this.take_ownership(cx);
            this.sync_blink(cx);
        })
        .detach();
        cx.on_focus(focus, window, |this, window, cx| {
            this.focused = true;
            this.active = window.is_window_active();
            this.take_ownership(cx);
            this.sync_blink(cx);
        })
        .detach();
        cx.on_blur(focus, window, |this, _, cx| {
            this.focused = false;
            this.sync_blink(cx);
        })
        .detach();
    }

    /// Título do terminal (OSC 0/2 ou `title_changed`).
    #[must_use]
    pub fn title(&self) -> &SharedString {
        &self.title
    }

    /// O programa está na tela alternativa (vim, mc, weechat)?
    #[must_use]
    pub fn alt_screen(&self) -> bool {
        self.term.alt_screen().unwrap_or(false)
    }

    /// Tempo de UI gasto aplicando o stream desde a última chamada (a
    /// casca solta a vista escondida que gasta demais). O primeiro lote
    /// depois dela emite [`Busy`].
    pub fn take_busy(&mut self) -> std::time::Duration {
        std::mem::take(&mut self.busy)
    }

    /// Aplica um lote de eventos do stream, na ordem. `false` = reabrir.
    fn apply_batch(&mut self, batch: Vec<DataEvent>, cx: &mut Context<Self>) -> bool {
        let started = std::time::Instant::now();
        let was_idle = self.busy.is_zero();
        let events = batch.len();
        let mut ok = true;
        for event in batch {
            // Depois de um erro o resto do lote é descartado: o stream
            // será reaberto e o snapshot novo substitui o estado.
            if !self.apply_one(event, cx) {
                ok = false;
                break;
            }
        }
        self.pull_term_events(cx);
        self.find_on_output(cx);
        self.restart_blink();
        self.probe.batch_applied();
        self.busy += started.elapsed();
        tracing::trace!(events, us = started.elapsed().as_micros(), "lote aplicado");
        if was_idle {
            cx.emit(Busy);
        }
        cx.notify();
        ok
    }

    /// Um evento; `false` = o stream precisa ser reaberto.
    fn apply_one(&mut self, event: DataEvent, cx: &mut Context<Self>) -> bool {
        match apply(&mut self.term, event) {
            Ok(Applied::Exit(code)) => self.set_status(Status::Exited(code), cx),
            Ok(Applied::Snapshot) => {
                self.set_status(Status::Live, cx);
                self.reapply_theme(Applied::Snapshot);
            }
            Ok(Applied::Theme) => self.reapply_theme(Applied::Theme),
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

    fn pull_term_events(&mut self, cx: &mut Context<Self>) {
        for event in self.term.take_events() {
            match event {
                exodus_term::TermEvent::Title(t) => self.title = t.into(),
                // OSC 52: o programa copiou (o Claude Code, ao selecionar com o
                // mouse). Só o painel em uso: saída em segundo plano não copia.
                exodus_term::TermEvent::Clipboard { primary, text } if self.focused => {
                    let item = gpui::ClipboardItem::new_string(text);
                    if primary {
                        cx.write_to_primary(item);
                    } else {
                        cx.write_to_clipboard(item);
                    }
                }
                _ => {}
            }
        }
    }

    /// O servidor mudou o tamanho (talvez outro dono): se somos donos e a
    /// janela cabe outro tamanho, pede de novo.
    fn after_server_resize(&mut self, cx: &mut Context<Self>) {
        if let Ok(size) = self.term.size()
            && self.resize.on_server_size(size, self.fit)
        {
            self.request_resize(cx);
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
            .relative()
            .size_full()
            .bg(bg)
            // O fundo é retângulo e o GPUI não recorta filho pelo canto do
            // cartão: sem isto o canto de baixo saía reto (dono,
            // 2026-12-14, visível no Slate). Raio de dentro da borda de 1 px.
            .rounded_b(px(crate::app::theme::PANE_RADIUS - 1.0))
            .cursor(self.mouse_cursor())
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
            .on_modifiers_changed(cx.listener(|v, e: &gpui::ModifiersChangedEvent, w, cx| {
                v.hover_path(w.mouse_position(), e.modifiers.control, cx);
            }))
            .child(TerminalElement::new(cx.entity()))
            .child(self.drop_zone(cx))
            .children(self.find_bar(cx))
            .children(self.path_menu(cx))
    }
}

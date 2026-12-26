//! O app Portas (dono, 2026-12-26): as portas dos hosts remotos, por host
//! e sessão. Cada linha é um túnel (deste app, do `rex forward` ou de
//! outro client) ou uma porta que um programa de terminal ouve e ainda
//! não tem túnel. Em cima, "Abrir porta…" na sessão do terminal focado,
//! com subdomínio opcional (`<sub>.localhost`), para o que não é de um
//! terminal (`docker compose up -d`).
//!
//! A vista só desenha as linhas que a casca manda ([`PortsView::set_rows`])
//! e avisa o que a pessoa pediu ([`PortsEvent`]); quem abre e fecha é a
//! casca (`app/port_open.rs`).

mod render;

use exodus_core::ports::{parse_port, valid_subdomain};
use exodus_proto::{BlockId, SessionId};
use gpui::{
    AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, SharedString, Subscription,
    Window,
};

use crate::text_edit::highlight::Plain;
use crate::text_edit::{EditorEvent, TextEditor};

/// Uma linha da lista.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortRow {
    /// Host (ID do modelo).
    pub host: String,
    /// Sessão.
    pub session: SessionId,
    /// "host › sessão", o título do grupo.
    pub place: String,
    /// Porta no host.
    pub remote: u16,
    /// Porta aqui, se tem túnel.
    pub local: Option<u16>,
    /// O programa que ouve a porta, se é de um terminal.
    pub program: Option<String>,
    /// Conexões passando agora.
    pub connections: u64,
    /// O bloco do túnel, se tem.
    pub tunnel: Option<BlockId>,
}

/// Onde o "Abrir porta…" abre: a sessão do terminal focado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortTarget {
    /// Host.
    pub host: String,
    /// Sessão.
    pub session: SessionId,
    /// "host › sessão".
    pub place: String,
}

/// O que a vista pede à casca.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PortsEvent {
    /// Abrir a porta no navegador (cria o túnel se faltar).
    Open {
        /// Host.
        host: String,
        /// Sessão.
        session: SessionId,
        /// Porta no host.
        remote: u16,
        /// `<sub>.localhost`, se pedido.
        sub: Option<String>,
    },
    /// Fechar o túnel.
    Close {
        /// Host.
        host: String,
        /// Sessão.
        session: SessionId,
        /// Bloco do túnel.
        block: BlockId,
    },
}

/// A lista das portas.
pub struct PortsView {
    pub(super) rows: Vec<PortRow>,
    pub(super) target: Option<PortTarget>,
    pub(super) port_field: Entity<TextEditor>,
    pub(super) sub_field: Entity<TextEditor>,
    /// Erro do formulário (porta ou subdomínio inválidos).
    pub(super) error: Option<SharedString>,
    focus: FocusHandle,
    _subs: Vec<Subscription>,
}

impl EventEmitter<PortsEvent> for PortsView {}

impl Focusable for PortsView {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl PortsView {
    /// Vazia, esperando as linhas.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = |hint: &'static str| {
            let style = crate::notes::style::field(hint);
            move |cx: &mut Context<TextEditor>| TextEditor::new("", style, Box::new(Plain), cx)
        };
        let port_field = cx.new(field(t!("ports.panel.port_hint")));
        let sub_field = cx.new(field(t!("ports.panel.sub_hint")));
        let subs = vec![
            cx.subscribe_in(&port_field, window, Self::on_field),
            cx.subscribe_in(&sub_field, window, Self::on_field),
        ];
        Self {
            rows: Vec::new(),
            target: None,
            port_field,
            sub_field,
            error: None,
            focus: cx.focus_handle(),
            _subs: subs,
        }
    }

    /// As linhas e a sessão do "Abrir porta…" (`None` = o terminal
    /// focado não é de host remoto).
    pub fn set_rows(
        &mut self,
        rows: Vec<PortRow>,
        target: Option<PortTarget>,
        cx: &mut Context<Self>,
    ) {
        if self.rows != rows || self.target != target {
            self.rows = rows;
            self.target = target;
            cx.notify();
        }
    }

    fn on_field(
        &mut self,
        _: &Entity<TextEditor>,
        e: &EditorEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match e {
            EditorEvent::Submit => self.submit(cx),
            EditorEvent::Changed if self.error.is_some() => {
                self.error = None;
                cx.notify();
            }
            EditorEvent::Changed | EditorEvent::Escape => {}
        }
    }

    /// O "Abrir" do formulário.
    pub(super) fn submit(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.target.clone() else {
            return;
        };
        let port_text = self.port_field.read(cx).text();
        let sub_text = self.sub_field.read(cx).text().trim().to_owned();
        let Some(remote) = parse_port(&port_text) else {
            self.error = Some(t!("ports.panel.bad_port").into());
            return cx.notify();
        };
        if !sub_text.is_empty() && !valid_subdomain(&sub_text) {
            self.error = Some(t!("ports.panel.bad_sub").into());
            return cx.notify();
        }
        let sub = Some(sub_text).filter(|s| !s.is_empty());
        cx.emit(PortsEvent::Open {
            host: target.host,
            session: target.session,
            remote,
            sub,
        });
    }

    /// O subdomínio digitado, se válido (o ↗ das linhas também usa).
    pub(super) fn sub(&self, cx: &gpui::App) -> Option<String> {
        let s = self.sub_field.read(cx).text().trim().to_owned();
        valid_subdomain(&s).then_some(s)
    }
}

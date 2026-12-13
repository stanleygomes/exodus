//! A ponte entre a casca e a tela Hosts: uma entidade que a casca mantém
//! em dia (linhas com estado, lista do Rex, avisos) e que a janela observa.
//! Edições saem como [`HostRequest`]; a casca manda ao Rex principal e
//! devolve o resultado em [`HostDirectory::finished`].

use exodus_core::hosts::{HostDiagnostic, HostEdit, HostSync};
use gpui::{Context, EventEmitter};

use super::host_form::HostLine;

/// Pedido da tela Hosts.
#[derive(Debug, Clone, PartialEq)]
pub enum HostRequest {
    /// Adicionar, renomear ou remover (já validado contra a lista).
    Edit(HostEdit),
}

/// O que a tela Hosts mostra.
#[derive(Debug, Default)]
pub struct HostDirectory {
    lines: Vec<HostLine>,
    sync: HostSync,
    diagnostics: Vec<HostDiagnostic>,
    /// Edição em andamento.
    busy: bool,
    /// Erro da última edição.
    error: Option<String>,
    /// Edições que terminaram bem (a janela fecha o formulário ao ver
    /// esse número mudar).
    done: u64,
}

impl EventEmitter<HostRequest> for HostDirectory {}

impl HostDirectory {
    /// As máquinas, na ordem da lateral.
    #[must_use]
    pub fn lines(&self) -> &[HostLine] {
        &self.lines
    }

    /// A lista do Rex principal (para validar o formulário).
    #[must_use]
    pub const fn sync(&self) -> &HostSync {
        &self.sync
    }

    /// Avisos do Rex sobre os hosts declarados.
    #[must_use]
    pub fn diagnostics(&self) -> &[HostDiagnostic] {
        &self.diagnostics
    }

    /// Edição mandada e ainda sem resposta?
    #[must_use]
    pub const fn busy(&self) -> bool {
        self.busy
    }

    /// Erro da última edição.
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Quantas edições terminaram bem.
    #[must_use]
    pub const fn done(&self) -> u64 {
        self.done
    }

    /// Linhas novas (só avisa quem observa se mudou algo).
    pub fn set_lines(&mut self, lines: Vec<HostLine>, cx: &mut Context<Self>) {
        if lines != self.lines {
            self.lines = lines;
            cx.notify();
        }
    }

    /// A lista do Rex mudou.
    pub fn set_list(
        &mut self,
        sync: HostSync,
        diagnostics: Vec<HostDiagnostic>,
        cx: &mut Context<Self>,
    ) {
        self.sync = sync;
        self.diagnostics = diagnostics;
        cx.notify();
    }

    /// A janela pede uma edição.
    pub fn request(&mut self, edit: HostEdit, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        cx.emit(HostRequest::Edit(edit));
        cx.notify();
    }

    /// A casca terminou a edição.
    pub fn finished(&mut self, result: Result<(), String>, cx: &mut Context<Self>) {
        self.busy = false;
        match result {
            Ok(()) => self.done += 1,
            Err(e) => self.error = Some(e),
        }
        cx.notify();
    }
}

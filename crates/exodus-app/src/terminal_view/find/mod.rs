//! Buscar no terminal atual (Ctrl+Shift+F, ação `terminal.find`): barra
//! flutuante no topo do cartão, destaque de todas as ocorrências (a atual
//! em outra cor) e rolagem até a atual.
//!
//! A busca anda aos poucos (`Term::search_step` com orçamento por passo),
//! numa tarefa que dorme entre os passos: histórico grande não trava o
//! quadro. Saída nova com a barra aberta agenda uma atualização com
//! debounce; a atual continua a mesma e o scroll não pula.
//!
//! Pontos de contato com a vista: o campo `find`, o gancho de tecla no
//! `on_key_down`, o texto do IME, `on_output` no lote aplicado, os trechos
//! na pintura e a barra no `render`.

mod bar;
pub mod keys;
pub mod state;

use std::time::Duration;

use exodus_term::{SearchMatch, SearchProgress};
use gpui::{Context, KeyDownEvent, Task};

use super::TerminalView;
use keys::FindKey;
use state::{FindState, Span};

/// Passos da libghostty-vt por rodada: 4 dá ~3 ms no pior caso (16 mil
/// linhas, `--release`; ver o bench do `exodus-term`). 32 passava de 13 ms.
const BUDGET: usize = 4;
/// Pausa entre rodadas enquanto procura (deixa o quadro respirar).
const STEP_PAUSE: Duration = Duration::from_millis(4);
/// Espera depois de saída nova antes de atualizar a busca.
const OUTPUT_DEBOUNCE: Duration = Duration::from_millis(120);

/// Busca de uma vista: estado + tarefa que avança a busca.
#[derive(Default)]
pub struct Find {
    state: FindState,
    task: Option<Task<()>>,
    /// A tarefa está rodando (saída nova não agenda outra).
    busy: bool,
}

impl Find {
    /// Estado (para testes e para o desenho).
    #[must_use]
    pub const fn state(&self) -> &FindState {
        &self.state
    }
}

impl TerminalView {
    /// Trata a tecla se for da busca; `true` = consumida.
    pub(super) fn find_key(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        if keys::is_find(&crate::settings::live::active_keymap(cx), &e.keystroke) {
            self.open_find(cx);
            return true;
        }
        if !self.find.state.is_open() {
            return false;
        }
        match keys::classify(&e.keystroke) {
            FindKey::Close => self.close_find(cx),
            FindKey::Next => self.find_go(FindState::older, cx),
            FindKey::Prev => self.find_go(FindState::newer, cx),
            FindKey::Backspace => self.find_edit(FindState::backspace, cx),
            FindKey::ToggleCase => self.find_edit(
                |s| {
                    s.toggle_case();
                    true
                },
                cx,
            ),
            FindKey::Paste => {
                let text = cx.read_from_clipboard().and_then(|c| c.text());
                if let Some(text) = text {
                    self.find_edit(|s| s.push(&text), cx);
                }
            }
            FindKey::Insert(text) => {
                self.find_text(&text, cx);
            }
            FindKey::Pass => return false,
            FindKey::Ignore => {}
        }
        true
    }

    /// Texto confirmado (teclado ou IME) com a barra aberta; `true` =
    /// foi para a busca.
    pub(super) fn find_text(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        if !self.find.state.is_open() {
            return false;
        }
        self.find_edit(|s| s.push(text), cx);
        true
    }

    /// Abre a barra; a seleção de uma linha vira o texto procurado.
    pub(super) fn open_find(&mut self, cx: &mut Context<Self>) {
        self.find.state.open();
        let picked = self.term.selection_text().ok().flatten();
        if let Some(text) = picked.filter(|t| !t.is_empty() && !t.contains('\n')) {
            self.find.state.set_query(&text);
        }
        self.restart_search(cx);
    }

    /// Fecha a barra e apaga os destaques.
    pub(super) fn close_find(&mut self, cx: &mut Context<Self>) {
        self.find.state.close();
        self.find.task = None;
        self.find.busy = false;
        self.term.search_clear();
        cx.notify();
    }

    /// Chegou saída nova: atualiza a busca depois do debounce.
    pub(super) fn find_on_output(&mut self, cx: &mut Context<Self>) {
        if self.find.state.is_open() && !self.find.busy {
            self.schedule_search(OUTPUT_DEBOUNCE, cx);
        }
    }

    /// Trechos a destacar na viewport atual.
    pub(super) fn find_spans(&self) -> Vec<Span> {
        if !self.find.state.is_open() {
            return Vec::new();
        }
        let (Ok(bar), Ok((cols, rows))) = (self.term.scrollbar(), self.term.size()) else {
            return Vec::new();
        };
        self.find.state.spans(bar.offset, rows, cols)
    }

    fn find_edit(&mut self, edit: impl FnOnce(&mut FindState) -> bool, cx: &mut Context<Self>) {
        if edit(&mut self.find.state) {
            self.restart_search(cx);
        }
    }

    fn find_go(&mut self, step: fn(&mut FindState) -> Option<SearchMatch>, cx: &mut Context<Self>) {
        if let Some(m) = step(&mut self.find.state) {
            self.scroll_to_match(m);
        }
        cx.notify();
    }

    fn scroll_to_match(&mut self, m: SearchMatch) {
        if let Err(e) = self.term.scroll_to_row(m.start.row) {
            tracing::warn!(error = %e, "rolar até a ocorrência falhou");
        }
    }

    fn restart_search(&mut self, cx: &mut Context<Self>) {
        let state = &self.find.state;
        if let Err(e) = self.term.search_set(state.query(), state.options()) {
            tracing::warn!(error = %e, "busca recusada pelo terminal");
        }
        let searching = !self.find.state.query().is_empty();
        self.find.state.set_running(searching);
        self.schedule_search(Duration::ZERO, cx);
        cx.notify();
    }

    /// Começa a tarefa que avança a busca (troca a anterior).
    fn schedule_search(&mut self, delay: Duration, cx: &mut Context<Self>) {
        self.find.busy = true;
        self.find.task = Some(cx.spawn(async move |this, cx| {
            let mut pause = delay;
            loop {
                cx.background_executor().timer(pause).await;
                let more = this.update(cx, |v, cx| v.search_round(cx)).unwrap_or(false);
                if !more {
                    break;
                }
                pause = STEP_PAUSE;
            }
            let _ = this.update(cx, |v, _| v.find.busy = false);
        }));
    }

    /// Uma rodada: avança e, no fim, pega as ocorrências e rola se a atual
    /// é nova.
    /// `true` = ainda há trabalho.
    fn search_round(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.find.state.is_open() {
            return false;
        }
        let progress = match self.term.search_step(BUDGET) {
            Ok(p) => p,
            Err(e) => {
                tracing::warn!(error = %e, "passo da busca falhou");
                SearchProgress::Complete
            }
        };
        let running = progress == SearchProgress::Running;
        self.find.state.set_running(running);
        // Ler as ocorrências custa (16 mil = ~4 ms): só no fim da busca.
        if !running {
            let matches = self.term.search_matches().unwrap_or_default();
            if let Some(m) = self.find.state.apply_matches(matches) {
                self.scroll_to_match(m);
            }
        }
        cx.notify();
        running
    }
}

//! "Importar do VS Code" sem GPUI (PLAN §7.5.1): a origem escolhida, a
//! prévia do core (vai entrar, conflita, pulados) e o que o usuário marcou.
//!
//! - "Vai entrar" começa marcado; "conflita" começa em **manter**.
//! - Proteção: entrada que toma Ctrl+C/D/K/L/R/Z puro do terminal começa
//!   desmarcada, os botões "todos" não a marcam e marcar pede confirmação
//!   explícita (o primeiro clique só pergunta).
//! - [`ImportState::merged`] devolve o `[keybindings]` novo; quem grava é a
//!   `Store` (só essa seção, pelo caminho normal do config).

use crate::i18n::join_and;
use std::collections::BTreeMap;

use exodus_core::keymap::import::{
    Context, Entry, ImportPlan, SkipReason, Skipped, Source, apply_import,
};

use super::shortcuts::{label, pretty};

/// De qual lista é a entrada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum List {
    /// Vai entrar.
    Ready,
    /// Conflita com um atalho atual.
    Conflicts,
}

/// Estado de uma entrada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// Fica de fora (no conflito: manter o atual).
    Off,
    /// Entra (no conflito: substituir).
    On,
    /// Tecla do terminal: esperando o "Confirmo".
    Asking,
}

/// A prévia aberta na tela Atalhos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportState {
    /// As origens encontradas.
    pub sources: Vec<Source>,
    /// A origem escolhida (índice em `sources`).
    pub chosen: Option<usize>,
    /// A prévia da origem escolhida.
    pub plan: Option<ImportPlan>,
    /// Erro ao ler a origem.
    pub error: Option<String>,
    ready: Vec<Mark>,
    conflicts: Vec<Mark>,
}

impl ImportState {
    /// Começa sem origem escolhida (com uma só, já escolhe).
    #[must_use]
    pub fn new(sources: Vec<Source>) -> Self {
        Self {
            sources,
            chosen: None,
            plan: None,
            error: None,
            ready: Vec::new(),
            conflicts: Vec::new(),
        }
    }

    /// Mostra a prévia de `index` (ou o erro de leitura).
    pub fn set_plan(&mut self, index: usize, plan: Result<ImportPlan, String>) {
        self.chosen = Some(index);
        match plan {
            Ok(plan) => {
                self.ready = plan.ready.iter().map(|e| initial(e, true)).collect();
                self.conflicts = plan.conflicts.iter().map(|e| initial(e, false)).collect();
                self.plan = Some(plan);
                self.error = None;
            }
            Err(e) => {
                self.plan = None;
                self.error = Some(e);
                self.ready.clear();
                self.conflicts.clear();
            }
        }
    }

    /// Estado de uma entrada.
    #[must_use]
    pub fn mark(&self, list: List, index: usize) -> Mark {
        self.marks(list).get(index).copied().unwrap_or(Mark::Off)
    }

    /// Clique na entrada: liga/desliga; tecla do terminal desligada pede
    /// confirmação antes.
    pub fn toggle(&mut self, list: List, index: usize) {
        let guarded = self.entry(list, index).is_some_and(|e| e.guarded);
        if let Some(mark) = self.marks_mut(list).get_mut(index) {
            *mark = match (*mark, guarded) {
                (Mark::Off, true) => Mark::Asking,
                (Mark::Off, false) => Mark::On,
                (Mark::On | Mark::Asking, _) => Mark::Off,
            };
        }
    }

    /// "Confirmo": a tecla do terminal entra.
    pub fn confirm(&mut self, list: List, index: usize) {
        if let Some(mark) = self.marks_mut(list).get_mut(index)
            && *mark == Mark::Asking
        {
            *mark = Mark::On;
        }
    }

    /// "Todos": liga ou desliga a lista inteira (teclas do terminal nunca
    /// são ligadas por aqui).
    pub fn set_all(&mut self, list: List, on: bool) {
        let guarded: Vec<bool> = self.entries(list).iter().map(|e| e.guarded).collect();
        for (mark, guarded) in self.marks_mut(list).iter_mut().zip(guarded) {
            *mark = match (on, guarded) {
                (true, false) => Mark::On,
                (true, true) if *mark == Mark::On => Mark::On,
                _ => Mark::Off,
            };
        }
    }

    /// Quantas entram se aplicar agora.
    #[must_use]
    pub fn chosen_count(&self) -> usize {
        self.chosen_entries().len()
    }

    /// O `[keybindings]` com as entradas marcadas.
    #[must_use]
    pub fn merged(&self, raw: &BTreeMap<String, String>) -> BTreeMap<String, String> {
        apply_import(raw, &self.chosen_entries())
    }

    /// As entradas de uma lista.
    #[must_use]
    pub fn entries(&self, list: List) -> &[Entry] {
        self.plan.as_ref().map_or(&[], |p| match list {
            List::Ready => &p.ready,
            List::Conflicts => &p.conflicts,
        })
    }

    /// Os pulados.
    #[must_use]
    pub fn skipped(&self) -> &[Skipped] {
        self.plan.as_ref().map_or(&[], |p| &p.skipped)
    }

    fn chosen_entries(&self) -> Vec<&Entry> {
        [List::Ready, List::Conflicts]
            .into_iter()
            .flat_map(|list| {
                self.entries(list)
                    .iter()
                    .zip(self.marks(list))
                    .filter(|(_, m)| **m == Mark::On)
                    .map(|(e, _)| e)
            })
            .collect()
    }

    fn entry(&self, list: List, index: usize) -> Option<&Entry> {
        self.entries(list).get(index)
    }

    fn marks(&self, list: List) -> &[Mark] {
        match list {
            List::Ready => &self.ready,
            List::Conflicts => &self.conflicts,
        }
    }

    fn marks_mut(&mut self, list: List) -> &mut Vec<Mark> {
        match list {
            List::Ready => &mut self.ready,
            List::Conflicts => &mut self.conflicts,
        }
    }
}

const fn initial(entry: &Entry, on: bool) -> Mark {
    if on && !entry.guarded {
        Mark::On
    } else {
        Mark::Off
    }
}

/// A linha de uma entrada: `Ctrl+K → Mostrar ou esconder o painel direito`.
#[must_use]
pub fn entry_text(entry: &Entry) -> String {
    let what = if entry.action == exodus_core::keymap::Action::None {
        t!(
            "settings.import.disables",
            key = entry.current.map(label).unwrap_or_default()
        )
    } else {
        label(entry.action)
    };
    t!(
        "settings.import.entry",
        key = pretty(&entry.key),
        what = what,
        context = context_text(entry.context)
    )
}

/// O atalho atual que a entrada substitui.
#[must_use]
pub fn current_text(entry: &Entry) -> String {
    entry.current.map_or_else(String::new, |a| {
        t!("settings.import.current", action = label(a))
    })
}

fn context_text(context: Context) -> &'static str {
    match context {
        Context::Global => t!("settings.import.ctx_global"),
        Context::Editor => t!("settings.import.ctx_editor"),
        Context::Terminal => t!("settings.import.ctx_terminal"),
    }
}

/// Um pulado com o motivo, no idioma da interface.
#[must_use]
pub fn skipped_text(s: &Skipped) -> String {
    let why = match &s.reason {
        SkipReason::Chord => t!("settings.import.skip_chord").to_owned(),
        SkipReason::InvalidKey(e) => t!("settings.import.skip_invalid_key", error = e),
        SkipReason::UnsupportedWhen(w) => t!("settings.import.skip_when", when = w),
        SkipReason::UnknownCommand => t!("settings.import.skip_unknown").to_owned(),
        SkipReason::HasArgs => t!("settings.import.skip_args").to_owned(),
        SkipReason::WrongContext(c) => {
            t!("settings.import.skip_context", context = context_text(*c))
        }
        SkipReason::RemovalWithoutPair => t!("settings.import.skip_removal").to_owned(),
        SkipReason::SameKey(actions) => {
            let names: Vec<String> = actions.iter().map(|a| a.name()).collect();
            t!("settings.import.skip_same_key", actions = join_and(&names))
        }
        SkipReason::AlreadyBound => t!("settings.import.skip_bound").to_owned(),
        SkipReason::Malformed => t!("settings.import.skip_malformed").to_owned(),
    };
    let key = if s.key.is_empty() {
        "?".to_owned()
    } else {
        super::shortcuts::pretty_text(&s.key)
    };
    t!(
        "settings.import.skipped_line",
        key = key,
        command = s.command,
        why = why
    )
}

/// Aviso das teclas do terminal.
#[must_use]
pub fn guard_text(entry: &Entry) -> String {
    t!("settings.import.guard", key = pretty(&entry.key))
}

#[cfg(test)]
mod tests;

//! Modelo do editor, sem GPUI: texto, seleções (uma ou várias: Ctrl+D,
//! Alt+clique), desfazer e o trecho em composição do IME. Tudo em bytes
//! UTF-8; o que depende de onde a linha quebra na tela (subir/descer,
//! Home/End visuais) fica no `layout`.
//!
//! Toda troca de texto passa por [`TextModel::transact`]: um passo do
//! desfazer, a versão sobe e cada troca entra no diário
//! ([`TextModel::take_changes`]) que a quebra de linha e o realce leem
//! para refazer só o que mudou.

use std::ops::Range;

use super::buffer::{Buffer, Change};
use super::history::{Edit, History, Step};

/// Seleção: `anchor` fica parado, `head` é o cursor.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Selection {
    /// Onde a seleção começou.
    pub anchor: usize,
    /// O cursor.
    pub head: usize,
}

impl Selection {
    /// Só o cursor, em `at`.
    #[must_use]
    pub const fn caret(at: usize) -> Self {
        Self {
            anchor: at,
            head: at,
        }
    }

    /// Intervalo em ordem.
    #[must_use]
    pub fn range(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    /// Nada selecionado?
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    /// O cursor está no começo (seleção de trás para a frente)?
    #[must_use]
    pub const fn reversed(&self) -> bool {
        self.head < self.anchor
    }
}

/// Como ficam as seleções depois de uma troca.
#[derive(Debug, Clone)]
pub enum After {
    /// Cada seleção vira um cursor no fim do que entrou no lugar dela.
    Carets,
    /// Âncora e cursor seguem o texto (trocas em volta, não dentro).
    Follow,
    /// Estas (já no texto novo).
    Given(Vec<Selection>),
}

/// Texto + seleções + histórico.
#[derive(Debug, Clone, Default)]
pub struct TextModel {
    pub(super) buffer: Buffer,
    /// Em ordem, sem sobreposição; nunca vazia.
    pub(super) sels: Vec<Selection>,
    /// A seleção principal (a última criada).
    pub(super) primary: usize,
    pub(super) history: History,
    pub(super) marked: Option<Range<usize>>,
    /// Composição do IME aberta (o que havia antes dela).
    pub(super) compose: Option<Compose>,
    version: u64,
    changes: Vec<Change>,
    saved: u64,
}

/// O estado de antes de uma composição do IME.
#[derive(Debug, Clone, Default)]
pub(super) struct Compose {
    pub(super) at: usize,
    pub(super) removed: String,
    pub(super) before: Vec<Selection>,
}

impl TextModel {
    /// Modelo com `text` e o cursor no começo.
    #[must_use]
    pub fn new(text: &str) -> Self {
        Self {
            buffer: Buffer::new(text),
            sels: vec![Selection::default()],
            ..Self::default()
        }
    }

    /// O texto.
    #[must_use]
    pub const fn buffer(&self) -> &Buffer {
        &self.buffer
    }

    /// O texto inteiro, como `String`.
    #[must_use]
    pub fn text(&self) -> String {
        self.buffer.text()
    }

    /// Sobe a cada mudança de texto (para caches).
    #[must_use]
    pub const fn version(&self) -> u64 {
        self.version
    }

    /// As trocas desde a última leitura, em ordem (cada uma nas posições
    /// do texto depois das anteriores).
    pub fn take_changes(&mut self) -> Vec<Change> {
        std::mem::take(&mut self.changes)
    }

    /// A seleção principal.
    #[must_use]
    pub fn selection(&self) -> Selection {
        self.sels.get(self.primary).copied().unwrap_or_default()
    }

    /// Todas as seleções, em ordem no texto.
    #[must_use]
    pub fn selections(&self) -> &[Selection] {
        &self.sels
    }

    /// Trecho em composição do IME.
    #[must_use]
    pub fn marked(&self) -> Option<Range<usize>> {
        self.marked.clone()
    }

    /// Há mudança desde o último [`Self::mark_saved`]?
    #[must_use]
    pub fn is_modified(&self) -> bool {
        self.history.head() != self.saved
    }

    /// O texto atual é o que está no disco.
    pub fn mark_saved(&mut self) {
        self.history.seal();
        self.saved = self.history.head();
    }

    /// Troca as seleções (ajustadas, em ordem, juntando as que se
    /// sobrepõem); `primary` indexa `sels`. Fecha o grupo do desfazer.
    pub fn set_selections(&mut self, sels: Vec<Selection>, primary: usize) {
        let (sels, primary) = self.normalized(sels, primary);
        if sels != self.sels {
            self.history.seal();
        }
        self.sels = sels;
        self.primary = primary;
    }

    fn normalized(&self, sels: Vec<Selection>, primary: usize) -> (Vec<Selection>, usize) {
        let mut tagged: Vec<(Selection, bool)> = sels
            .into_iter()
            .enumerate()
            .map(|(i, s)| {
                let s = Selection {
                    anchor: self.buffer.clamp(s.anchor),
                    head: self.buffer.clamp(s.head),
                };
                (s, i == primary)
            })
            .collect();
        if tagged.is_empty() {
            tagged.push((Selection::default(), true));
        }
        tagged.sort_by_key(|(s, _)| (s.range().start, s.range().end));
        let merged = merge(tagged);
        let primary = merged
            .iter()
            .position(|(_, p)| *p)
            .unwrap_or(merged.len() - 1);
        (merged.into_iter().map(|(s, _)| s).collect(), primary)
    }

    /// Uma seleção só.
    pub fn select(&mut self, sel: Selection) {
        self.set_selections(vec![sel], 0);
    }

    /// Acrescenta uma seleção (Alt+clique, Ctrl+D); vira a principal.
    pub fn add_selection(&mut self, sel: Selection) {
        let mut sels = self.sels.clone();
        sels.push(sel);
        let primary = sels.len() - 1;
        self.set_selections(sels, primary);
    }

    /// Leva o cursor a `offset` (uma seleção só); `extend` mantém a
    /// âncora da principal (Shift).
    pub fn move_to(&mut self, offset: usize, extend: bool) {
        let anchor = if extend {
            self.selection().anchor
        } else {
            offset
        };
        self.select(Selection {
            anchor,
            head: offset,
        });
    }

    /// Move cada cursor para onde `f` manda; `extend` mantém as âncoras.
    pub fn move_each(&mut self, extend: bool, mut f: impl FnMut(&Buffer, Selection) -> usize) {
        let sels: Vec<Selection> = self
            .sels
            .iter()
            .map(|s| {
                let head = f(&self.buffer, *s);
                let anchor = if extend { s.anchor } else { head };
                Selection { anchor, head }
            })
            .collect();
        self.set_selections(sels, self.primary);
    }

    /// Texto da seleção principal, se houver.
    #[must_use]
    pub fn selected_text(&self) -> Option<String> {
        let sel = self.selection();
        (!sel.is_empty()).then(|| self.buffer.slice(sel.range()))
    }

    /// Aplica as trocas (sem sobreposição, em qualquer ordem) como um
    /// passo do desfazer. Fecha a composição do IME, se houver.
    pub fn transact(&mut self, edits: Vec<(Range<usize>, String)>, after: After) {
        self.settle_compose();
        let (before, primary) = (self.sels.clone(), self.primary);
        let mut edits: Vec<(Range<usize>, String)> = edits
            .into_iter()
            .map(|(r, t)| {
                let start = self.buffer.clamp(r.start);
                (start..self.buffer.clamp(r.end).max(start), t)
            })
            .filter(|(r, t)| !(r.is_empty() && t.is_empty()))
            .collect();
        // De trás para a frente: cada troca usa as posições originais.
        edits.sort_by_key(|(r, _)| std::cmp::Reverse(r.start));
        let mut done = Vec::with_capacity(edits.len());
        for (range, text) in &edits {
            let (at, removed) = self.swap(range.clone(), text);
            if removed != *text {
                done.push(Edit {
                    at,
                    removed,
                    inserted: text.clone(),
                });
            }
        }
        let sels = match after {
            After::Given(sels) => sels,
            After::Carets => {
                let m = |p| map_pos(p, &edits);
                before.iter().map(|s| Selection::caret(m(s.head))).collect()
            }
            After::Follow => before
                .iter()
                .map(|s| Selection {
                    anchor: map_pos(s.anchor, &edits),
                    head: map_pos(s.head, &edits),
                })
                .collect(),
        };
        (self.sels, self.primary) = self.normalized(sels, primary);
        self.record(done, before);
    }

    /// Troca sem histórico; devolve onde e o que saiu.
    pub(super) fn swap(&mut self, range: Range<usize>, text: &str) -> (usize, String) {
        let removed = self.buffer.slice(range.clone());
        let change = self.buffer.replace_tracked(range, text);
        self.sels = vec![Selection::caret(change.new_end)];
        self.primary = 0;
        self.marked = None;
        self.version += 1;
        self.changes.push(change);
        (change.start, removed)
    }

    pub(super) fn record(&mut self, edits: Vec<Edit>, before: Vec<Selection>) {
        if edits.is_empty() {
            return;
        }
        self.history.record(Step {
            edits,
            before,
            after: self.sels.clone(),
            id: 0,
        });
    }

    /// Texto novo sem histórico (abrir outro documento).
    pub fn reset(&mut self, text: &str) {
        self.compose = None;
        self.swap(0..self.buffer.len(), text);
        self.sels = vec![Selection::default()];
        self.history.clear();
        self.saved = 0;
    }

    /// Desfaz o último passo; `false` se não havia ou se o IME compõe (o
    /// histórico não conhece o texto em composição).
    pub fn undo(&mut self) -> bool {
        if self.composing() {
            return false;
        }
        let Some(step) = self.history.pop_undo() else {
            return false;
        };
        self.apply(&step.inverse());
        true
    }

    /// Refaz o último desfeito; `false` se não havia ou se o IME compõe.
    pub fn redo(&mut self) -> bool {
        if self.composing() {
            return false;
        }
        let Some(step) = self.history.pop_redo() else {
            return false;
        };
        self.apply(&step);
        true
    }

    fn apply(&mut self, step: &Step) {
        self.compose = None;
        for edit in &step.edits {
            let end = edit.at + edit.removed.len();
            self.swap(edit.at..end, &edit.inserted);
        }
        (self.sels, self.primary) = self.normalized(step.after.clone(), usize::MAX);
    }
}

/// Junta seleções em ordem que se sobrepõem (ou cursores no mesmo lugar).
fn merge(sorted: Vec<(Selection, bool)>) -> Vec<(Selection, bool)> {
    let mut out: Vec<(Selection, bool)> = Vec::with_capacity(sorted.len());
    for (s, p) in sorted {
        if let Some((last, lp)) = out.last_mut() {
            let (a, b) = (last.range(), s.range());
            if b.start < a.end || b.start == a.start {
                let end = a.end.max(b.end);
                *last = if last.reversed() {
                    Selection {
                        anchor: end,
                        head: a.start,
                    }
                } else {
                    Selection {
                        anchor: a.start,
                        head: end,
                    }
                };
                *lp |= p;
                continue;
            }
        }
        out.push((s, p));
    }
    out
}

/// Posição `pos` do texto de antes no texto de depois das trocas (de trás
/// para a frente, nas posições originais). Dentro de um trecho trocado
/// vai para o fim do que entrou.
#[must_use]
pub fn map_pos(pos: usize, edits: &[(Range<usize>, String)]) -> usize {
    let mut delta: isize = 0;
    for (range, text) in edits.iter().rev() {
        if pos >= range.end {
            delta += text.len() as isize - range.len() as isize;
        } else if pos >= range.start {
            return range.start.saturating_add_signed(delta) + text.len();
        } else {
            break;
        }
    }
    pos.saturating_add_signed(delta)
}

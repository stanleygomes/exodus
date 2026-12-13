//! Desfazer/refazer: cada passo guarda as trocas de texto (uma por cursor,
//! em ordem de aplicação) e as seleções antes e depois. Digitação seguida
//! (sem quebra de linha) e apagar seguido com um cursor só viram um passo;
//! qualquer outra coisa fecha o grupo.

use super::model::Selection;

/// Uma troca de texto: em `at`, `removed` virou `inserted`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    /// Byte onde a troca começa (no texto de quando ela foi aplicada).
    pub at: usize,
    /// Texto que saiu.
    pub removed: String,
    /// Texto que entrou.
    pub inserted: String,
}

impl Edit {
    /// A troca que desfaz esta.
    #[must_use]
    pub fn inverse(&self) -> Self {
        Self {
            at: self.at,
            removed: self.inserted.clone(),
            inserted: self.removed.clone(),
        }
    }

    fn is_typing(&self) -> bool {
        self.removed.is_empty() && !self.inserted.is_empty() && !self.inserted.contains('\n')
    }

    fn is_deleting(&self) -> bool {
        self.inserted.is_empty() && !self.removed.is_empty() && !self.removed.contains('\n')
    }

    /// Junta `next` a esta, se for continuação dela.
    fn absorb(&mut self, next: &Self) -> bool {
        if self.is_typing() && next.is_typing() && next.at == self.at + self.inserted.len() {
            self.inserted.push_str(&next.inserted);
        } else if self.is_deleting()
            && next.is_deleting()
            && next.at + next.removed.len() == self.at
        {
            // Backspace: o trecho novo vem antes.
            self.removed.insert_str(0, &next.removed);
            self.at = next.at;
        } else if self.is_deleting() && next.is_deleting() && next.at == self.at {
            // Delete para a frente: o trecho novo vem depois.
            self.removed.push_str(&next.removed);
        } else {
            return false;
        }
        true
    }
}

/// Um passo do desfazer: trocas aplicadas em sequência e as seleções.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    /// Trocas, na ordem em que foram aplicadas.
    pub edits: Vec<Edit>,
    /// Seleções antes.
    pub before: Vec<Selection>,
    /// Seleções depois.
    pub after: Vec<Selection>,
    /// Identidade (marca de "salvo").
    pub id: u64,
}

impl Step {
    /// O passo que desfaz este (trocas invertidas, de trás para a frente).
    #[must_use]
    pub fn inverse(&self) -> Self {
        Self {
            edits: self.edits.iter().rev().map(Edit::inverse).collect(),
            before: self.after.clone(),
            after: self.before.clone(),
            id: self.id,
        }
    }

    fn absorb(&mut self, next: &Self) -> bool {
        let ([mine], [theirs]) = (self.edits.as_mut_slice(), next.edits.as_slice()) else {
            return false;
        };
        if !mine.absorb(theirs) {
            return false;
        }
        self.after.clone_from(&next.after);
        true
    }
}

/// Pilhas de desfazer e refazer.
#[derive(Debug, Clone, Default)]
pub struct History {
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// O último passo ainda aceita continuação.
    open: bool,
    next_id: u64,
}

/// Passos guardados no máximo (o mais velho sai).
const MAX_STEPS: usize = 1000;

impl History {
    /// Guarda um passo (apaga o refazer). O `id` é dado aqui.
    pub fn record(&mut self, mut step: Step) {
        self.redo.clear();
        if self.open
            && let Some(last) = self.undo.last_mut()
            && last.absorb(&step)
        {
            return;
        }
        self.next_id += 1;
        step.id = self.next_id;
        self.undo.push(step);
        if self.undo.len() > MAX_STEPS {
            self.undo.remove(0);
        }
        self.open = true;
    }

    /// Fecha o grupo atual (o cursor mudou, colou, etc.).
    pub fn seal(&mut self) {
        self.open = false;
    }

    /// Tira o último passo para desfazer.
    pub fn pop_undo(&mut self) -> Option<Step> {
        self.open = false;
        let step = self.undo.pop()?;
        self.redo.push(step.clone());
        Some(step)
    }

    /// Tira o último desfeito para refazer.
    pub fn pop_redo(&mut self) -> Option<Step> {
        self.open = false;
        let step = self.redo.pop()?;
        self.undo.push(step.clone());
        Some(step)
    }

    /// Identidade do estado atual (o passo no topo; 0 = nenhum).
    #[must_use]
    pub fn head(&self) -> u64 {
        self.undo.last().map_or(0, |s| s.id)
    }

    /// Esquece tudo.
    pub fn clear(&mut self) {
        let next_id = self.next_id;
        *self = Self {
            next_id,
            ..Self::default()
        };
    }
}

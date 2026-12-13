//! Desfazer/refazer: cada edição guarda o que saiu, o que entrou e a
//! seleção antes e depois. Digitação seguida (sem quebra de linha) e
//! apagar seguido viram um passo só; qualquer outra coisa fecha o grupo.

use super::model::Selection;

/// Uma troca de texto: em `at`, `removed` virou `inserted`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    /// Byte onde a troca começa.
    pub at: usize,
    /// Texto que saiu.
    pub removed: String,
    /// Texto que entrou.
    pub inserted: String,
    /// Seleção antes.
    pub before: Selection,
    /// Seleção depois.
    pub after: Selection,
}

impl Edit {
    /// A edição que desfaz esta.
    #[must_use]
    pub fn inverse(&self) -> Self {
        Self {
            at: self.at,
            removed: self.inserted.clone(),
            inserted: self.removed.clone(),
            before: self.after,
            after: self.before,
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
        self.after = next.after;
        true
    }
}

/// Pilhas de desfazer e refazer.
#[derive(Debug, Clone, Default)]
pub struct History {
    undo: Vec<Edit>,
    redo: Vec<Edit>,
    /// O último passo ainda aceita continuação.
    open: bool,
}

/// Passos guardados no máximo (o mais velho sai).
const MAX_STEPS: usize = 1000;

impl History {
    /// Guarda uma edição (apaga o refazer).
    pub fn record(&mut self, edit: Edit) {
        self.redo.clear();
        if self.open
            && let Some(last) = self.undo.last_mut()
            && last.absorb(&edit)
        {
            return;
        }
        self.undo.push(edit);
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
    pub fn pop_undo(&mut self) -> Option<Edit> {
        self.open = false;
        let edit = self.undo.pop()?;
        self.redo.push(edit.clone());
        Some(edit)
    }

    /// Tira o último desfeito para refazer.
    pub fn pop_redo(&mut self) -> Option<Edit> {
        self.open = false;
        let edit = self.redo.pop()?;
        self.undo.push(edit.clone());
        Some(edit)
    }

    /// Esquece tudo.
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

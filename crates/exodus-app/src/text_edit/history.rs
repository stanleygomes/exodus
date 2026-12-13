//! Desfazer/refazer: cada passo guarda as trocas de texto (uma por cursor,
//! em ordem de aplicação) e as seleções antes e depois. Digitação seguida
//! (sem quebra de linha) e apagar seguido com um cursor só viram um passo;
//! qualquer outra coisa fecha o grupo.

use std::ops::Range;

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
    /// Identidade do estado no fundo da pilha: 0 no começo; o `id` do
    /// passo mais velho que saiu pelo limite. Um "salvo" anterior a ele
    /// fica inalcançável (desfazer tudo não volta a parecer limpo).
    base: u64,
    /// Bytes guardados nas pilhas (texto que saiu + que entrou).
    bytes: usize,
}

/// Passos guardados no máximo (o mais velho sai).
const MAX_STEPS: usize = 1000;
/// Bytes guardados no máximo (log que muda direto não enche a memória).
const MAX_BYTES: usize = 32 * 1024 * 1024;

fn step_bytes(step: &Step) -> usize {
    step.edits
        .iter()
        .map(|e| e.removed.len() + e.inserted.len())
        .sum()
}

impl History {
    /// Guarda um passo (apaga o refazer). O `id` é dado aqui.
    pub fn record(&mut self, mut step: Step) {
        let dropped: usize = self.redo.drain(..).map(|s| step_bytes(&s)).sum();
        self.bytes = self.bytes.saturating_sub(dropped) + step_bytes(&step);
        if self.open
            && let Some(last) = self.undo.last_mut()
            && last.absorb(&step)
        {
            self.trim();
            return;
        }
        self.next_id += 1;
        step.id = self.next_id;
        self.undo.push(step);
        self.trim();
        self.open = true;
    }

    /// Tira os passos mais velhos além dos limites (sempre fica o último).
    fn trim(&mut self) {
        while self.undo.len() > 1 && (self.undo.len() > MAX_STEPS || self.bytes > MAX_BYTES) {
            let old = self.undo.remove(0);
            self.bytes = self.bytes.saturating_sub(step_bytes(&old));
            self.base = old.id;
        }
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

    /// Identidade do estado atual (o passo no topo; sem passo, o fundo).
    #[must_use]
    pub fn head(&self) -> u64 {
        self.undo.last().map_or(self.base, |s| s.id)
    }

    /// Esquece tudo (o fundo volta a 0).
    pub fn clear(&mut self) {
        let next_id = self.next_id;
        *self = Self {
            next_id,
            ..Self::default()
        };
    }
}

/// Junta as trocas cujas faixas se sobrepõem (dois cursores apagando a
/// mesma palavra): a faixa é a união e os textos vão em ordem. Deixa em
/// ordem crescente.
pub(super) fn merge_overlaps(edits: &mut Vec<(Range<usize>, String)>) {
    edits.sort_by_key(|(r, _)| (r.start, r.end));
    let mut out: Vec<(Range<usize>, String)> = Vec::with_capacity(edits.len());
    for (r, t) in edits.drain(..) {
        match out.last_mut() {
            Some((last, text)) if r.start < last.end => {
                last.end = last.end.max(r.end);
                text.push_str(&t);
            }
            _ => out.push((r, t)),
        }
    }
    *edits = out;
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

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(at: usize) -> Step {
        Step {
            edits: vec![Edit {
                at,
                removed: String::new(),
                inserted: "x".into(),
            }],
            before: Vec::new(),
            after: Vec::new(),
            id: 0,
        }
    }

    #[test]
    fn passo_velho_que_sai_torna_o_salvo_inalcancavel() {
        let mut h = History::default();
        let saved = h.head();
        for i in 0..=MAX_STEPS {
            h.seal();
            h.record(typed(i));
        }
        while h.pop_undo().is_some() {}
        assert_ne!(h.head(), saved, "o primeiro passo saiu: não volta a limpo");
    }

    #[test]
    fn salvo_ainda_na_pilha_continua_alcancavel() {
        let mut h = History::default();
        h.record(typed(0));
        h.seal();
        h.record(typed(1));
        let saved = h.head();
        h.seal();
        h.record(typed(2));
        let _ = h.pop_undo();
        assert_eq!(h.head(), saved);
    }

    #[test]
    fn limite_de_bytes_tira_os_passos_mais_velhos() {
        let mut h = History::default();
        let big = "y".repeat(MAX_BYTES / 2 + 1);
        for _ in 0..3 {
            h.seal();
            h.record(Step {
                edits: vec![Edit {
                    at: 0,
                    removed: String::new(),
                    inserted: big.clone(),
                }],
                before: Vec::new(),
                after: Vec::new(),
                id: 0,
            });
        }
        assert_eq!(h.undo.len(), 1, "só cabe o último");
        assert!(h.bytes <= big.len());
    }
}

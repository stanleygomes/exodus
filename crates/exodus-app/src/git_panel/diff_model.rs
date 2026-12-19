//! O diff aberto no painel, sem GPUI: as linhas na ordem da tela
//! (unificado ou lado a lado), a seleção de linhas (clique, Ctrl+clique,
//! arrasto) e o que ela vira para o motor ([`Picks`]).

use std::collections::BTreeSet;

use exodus_core::git::{DiffLine, FileDiff, LineKind, PatchAction, SideBySide, SideRow};

use super::ops::Picks;
use super::words::{Emphasis, emphasis};

/// De onde o diff veio (decide o que dá para fazer com ele).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffSource {
    /// Índice → arquivo: stage e descartar.
    Unstaged,
    /// HEAD → índice: unstage.
    Staged,
    /// Arquivo novo fora do git: só stage do arquivo inteiro.
    Untracked,
    /// Um commit do histórico (só leitura).
    Commit(String),
    /// Um stash (só leitura).
    Stash(usize),
    /// O arquivo do editor contra outro arquivo ou texto (só leitura).
    Compare(crate::editor::compare::CompareWith),
}

impl DiffSource {
    /// As ações por trecho/linha que valem aqui.
    #[must_use]
    pub const fn actions(&self) -> &'static [PatchAction] {
        match self {
            Self::Unstaged => &[PatchAction::Stage, PatchAction::Discard],
            Self::Staged => &[PatchAction::Unstage],
            _ => &[],
        }
    }
}

/// Como desenhar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Layout {
    /// Uma coluna, `-` e `+` intercalados.
    #[default]
    Unified,
    /// Antigo à esquerda, novo à direita.
    Split,
}

/// Uma linha da tela.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    /// Cabeçalho do trecho (`@@ ... @@`).
    Header {
        /// Trecho.
        hunk: usize,
        /// Texto do cabeçalho.
        text: String,
    },
    /// Unificado: uma linha do trecho.
    Line {
        /// Trecho.
        hunk: usize,
        /// Índice em `Hunk::lines`.
        line: usize,
    },
    /// Lado a lado: até duas linhas do trecho.
    Pair {
        /// Trecho.
        hunk: usize,
        /// Linha antiga (índice em `Hunk::lines`).
        left: Option<usize>,
        /// Linha nova.
        right: Option<usize>,
    },
}

/// O diff de um arquivo, pronto para a tela.
#[derive(Debug, Clone)]
pub struct DiffDoc {
    /// O diff do motor.
    pub file: FileDiff,
    /// De onde veio.
    pub source: DiffSource,
    /// Como desenhar.
    pub layout: Layout,
    /// Linhas na ordem da tela.
    pub rows: Vec<Row>,
    /// Palavras alteradas.
    pub emphasis: Emphasis,
    /// Linhas escolhidas: `(trecho, linha)`.
    pub selected: BTreeSet<(usize, usize)>,
    /// Onde o arrasto começou (linha da tela).
    anchor: Option<usize>,
}

impl DiffDoc {
    /// Diff novo, sem seleção.
    #[must_use]
    pub fn new(file: FileDiff, source: DiffSource, layout: Layout) -> Self {
        let emphasis = emphasis(&file.hunks);
        let mut doc = Self {
            file,
            source,
            layout,
            rows: Vec::new(),
            emphasis,
            selected: BTreeSet::new(),
            anchor: None,
        };
        doc.rebuild();
        doc
    }

    /// Troca unificado ↔ lado a lado (a seleção fica).
    pub fn set_layout(&mut self, layout: Layout) {
        self.layout = layout;
        self.rebuild();
    }

    fn rebuild(&mut self) {
        self.rows = match self.layout {
            Layout::Unified => unified_rows(&self.file),
            Layout::Split => split_rows(&self.file),
        };
    }

    /// A linha do motor por `(trecho, linha)`.
    #[must_use]
    pub fn line(&self, hunk: usize, line: usize) -> Option<&DiffLine> {
        self.file.hunks.get(hunk)?.lines.get(line)
    }

    fn changeable(&self, hunk: usize, line: usize) -> bool {
        self.line(hunk, line)
            .is_some_and(|l| l.kind != LineKind::Context)
    }

    /// As linhas que dá para escolher numa linha da tela.
    fn row_lines(&self, row: usize) -> Vec<(usize, usize)> {
        let lines = match self.rows.get(row) {
            Some(Row::Line { hunk, line }) => vec![(*hunk, *line)],
            Some(Row::Pair { hunk, left, right }) => {
                left.iter().chain(right).map(|l| (*hunk, *l)).collect()
            }
            _ => Vec::new(),
        };
        lines
            .into_iter()
            .filter(|&(h, l)| self.changeable(h, l))
            .collect()
    }

    /// Clique numa linha da tela (`side` escolhe a coluna no lado a lado:
    /// `Some(false)` = antiga). `toggle` = Ctrl (soma à seleção).
    pub fn click(&mut self, row: usize, side: Option<bool>, toggle: bool) {
        let mut lines = self.row_lines(row);
        if let (
            Some(right),
            Some(Row::Pair {
                left: l, right: r, ..
            }),
        ) = (side, self.rows.get(row))
        {
            let want = if right { *r } else { *l };
            lines.retain(|&(_, i)| Some(i) == want);
        }
        if !toggle {
            self.selected.clear();
        }
        for key in lines {
            if !self.selected.remove(&key) || !toggle {
                self.selected.insert(key);
            }
        }
        self.anchor = Some(row);
    }

    /// Arrasto até `row`: tudo entre a âncora e ela.
    pub fn drag_to(&mut self, row: usize) {
        let Some(anchor) = self.anchor else {
            return;
        };
        self.selected.clear();
        for r in anchor.min(row)..=anchor.max(row) {
            self.selected.extend(self.row_lines(r));
        }
    }

    /// Seleciona as linhas alteradas de um trecho inteiro.
    pub fn select_hunk(&mut self, hunk: usize) {
        self.selected.clear();
        if let Some(h) = self.file.hunks.get(hunk) {
            for (i, l) in h.lines.iter().enumerate() {
                if l.kind != LineKind::Context {
                    self.selected.insert((hunk, i));
                }
            }
        }
    }

    /// Limpa a seleção.
    pub fn clear_selection(&mut self) {
        self.selected.clear();
        self.anchor = None;
    }

    /// A seleção para o motor (um item por trecho tocado).
    #[must_use]
    pub fn picks(&self) -> Picks {
        let mut out: Picks = Vec::new();
        for &(h, l) in &self.selected {
            match out.last_mut() {
                Some((last, Some(lines))) if *last == h => lines.push(l),
                _ => out.push((h, Some(vec![l]))),
            }
        }
        out
    }

    /// A linha da tela do cabeçalho do trecho (para navegar).
    #[must_use]
    pub fn header_row(&self, hunk: usize) -> Option<usize> {
        self.rows
            .iter()
            .position(|r| matches!(r, Row::Header { hunk: h, .. } if *h == hunk))
    }

    /// O trecho de uma linha da tela.
    #[must_use]
    pub fn hunk_of(&self, row: usize) -> Option<usize> {
        match self.rows.get(row)? {
            Row::Header { hunk, .. } | Row::Line { hunk, .. } | Row::Pair { hunk, .. } => {
                Some(*hunk)
            }
        }
    }

    /// Contagem de `+` e `-`.
    #[must_use]
    pub fn stats(&self) -> (usize, usize) {
        let lines = self.file.hunks.iter().flat_map(|h| &h.lines);
        lines.fold((0, 0), |(a, r), l| match l.kind {
            LineKind::Added => (a + 1, r),
            LineKind::Removed => (a, r + 1),
            LineKind::Context => (a, r),
        })
    }
}

fn header_text(file: &FileDiff, hunk: usize) -> String {
    file.hunks.get(hunk).map_or_else(String::new, |h| {
        format!(
            "@@ -{},{} +{},{} @@ {}",
            h.old_start, h.old_len, h.new_start, h.new_len, h.section
        )
        .trim_end()
        .to_owned()
    })
}

fn unified_rows(file: &FileDiff) -> Vec<Row> {
    let mut rows = Vec::new();
    for (h, hunk) in file.hunks.iter().enumerate() {
        rows.push(Row::Header {
            hunk: h,
            text: header_text(file, h),
        });
        rows.extend((0..hunk.lines.len()).map(|line| Row::Line { hunk: h, line }));
    }
    rows
}

fn split_rows(file: &FileDiff) -> Vec<Row> {
    SideBySide::from_diff(file)
        .rows
        .into_iter()
        .map(|r| match r {
            SideRow::Hunk { hunk, header } => Row::Header { hunk, text: header },
            SideRow::Line { hunk, left, right } => Row::Pair {
                hunk,
                left: left.map(|c| c.line_index),
                right: right.map(|c| c.line_index),
            },
        })
        .collect()
}

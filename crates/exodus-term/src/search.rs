//! Busca no terminal (histórico + tela), sobre o módulo `search` da
//! libghostty-vt.
//!
//! A busca é incremental: [`Term::search_set`] define o texto,
//! [`Term::search_step`] avança um pedaço limitado (chame de novo enquanto
//! devolver [`SearchProgress::Running`] e, com a busca aberta, também quando
//! chegar saída nova: é assim que ela vê o que mudou) e
//! [`Term::search_matches`] devolve as ocorrências achadas até agora.
//!
//! A libghostty-vt compara bytes, ignorando maiúsculas/minúsculas só nas
//! letras ASCII. Com [`SearchOptions::case_sensitive`], as ocorrências são
//! filtradas pelo texto exato. Linhas quebradas pelo terminal (soft wrap)
//! contam como uma linha só; caractere largo ocupa as duas células.

use ghostty_vt::Terminal;
use ghostty_vt::screen::{CellWide, GridRef};
use ghostty_vt::search::{Search, Status};
use ghostty_vt::selection::{FormatOptions, Selection};
use ghostty_vt::terminal::{PointSpace, ScrollViewport};

use crate::TermError;
use crate::term::Term;

/// Opções da busca.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SearchOptions {
    /// Diferencia maiúsculas de minúsculas (padrão: não diferencia).
    pub case_sensitive: bool,
}

/// Uma posição absoluta: linha contando do topo do histórico (a mesma base
/// de [`crate::Scrollbar::offset`]) e coluna.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SearchPos {
    /// Linha absoluta (0 = linha mais antiga do histórico).
    pub row: u64,
    /// Coluna.
    pub col: u16,
}

/// Uma ocorrência, de `start` a `end` (inclusivos). Numa linha quebrada,
/// `end.row` é maior que `start.row`; num caractere largo no fim, `end.col`
/// já inclui a segunda célula.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SearchMatch {
    /// Primeira célula.
    pub start: SearchPos,
    /// Última célula (inclusiva).
    pub end: SearchPos,
}

/// Estado da busca depois de um [`Term::search_step`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchProgress {
    /// Ainda há trabalho: chame de novo (no próximo quadro, sem travar).
    Running,
    /// Em dia com o terminal.
    Complete,
}

/// Busca ativa de um `Term`.
#[derive(Debug)]
pub(crate) struct ActiveSearch {
    inner: Search,
    needle: String,
    options: SearchOptions,
}

impl ActiveSearch {
    fn new(terminal: &Terminal, needle: &str, options: SearchOptions) -> Result<Self, TermError> {
        let mut inner = Search::new(terminal)?;
        inner.set_needle(terminal, Some(needle))?;
        Ok(Self {
            inner,
            needle: needle.to_owned(),
            options,
        })
    }

    /// Recria sobre outro terminal (snapshot novo), com o mesmo texto.
    pub(crate) fn rebind(&self, terminal: &Terminal) -> Result<Self, TermError> {
        Self::new(terminal, &self.needle, self.options)
    }

    fn exact_case(&self) -> bool {
        self.options.case_sensitive && self.needle.bytes().any(|b| b.is_ascii_alphabetic())
    }
}

impl Term {
    /// Começa (ou recomeça) a busca por `needle`. Vazio limpa a busca.
    /// Nada é procurado aqui: chame [`Term::search_step`].
    pub fn search_set(&mut self, needle: &str, options: SearchOptions) -> Result<(), TermError> {
        if needle.is_empty() {
            self.search = None;
            return Ok(());
        }
        if let Some(active) = &self.search
            && active.needle == needle
        {
            if let Some(active) = &mut self.search {
                active.options = options;
            }
            return Ok(());
        }
        self.search = Some(ActiveSearch::new(&self.terminal, needle, options)?);
        Ok(())
    }

    /// Encerra a busca.
    pub fn search_clear(&mut self) {
        self.search = None;
    }

    /// Avança a busca com no máximo `budget` passos da libghostty-vt
    /// (cada passo é um pedaço limitado do histórico) e lê do terminal o que
    /// mudou desde a última chamada. Sem busca ativa, `Complete`.
    pub fn search_step(&mut self, budget: usize) -> Result<SearchProgress, TermError> {
        let Some(active) = &mut self.search else {
            return Ok(SearchProgress::Complete);
        };
        let search = &mut active.inner;
        search.feed(&self.terminal)?;
        for _ in 0..budget {
            match search.tick()? {
                Status::Running => {}
                Status::FeedRequired => search.feed(&self.terminal)?,
                Status::Complete => return Ok(SearchProgress::Complete),
            }
        }
        Ok(SearchProgress::Running)
    }

    /// Ocorrências achadas até agora, da mais antiga (topo do histórico) à
    /// mais nova. Vazio sem busca ativa.
    pub fn search_matches(&self) -> Result<Vec<SearchMatch>, TermError> {
        let Some(active) = &self.search else {
            return Ok(Vec::new());
        };
        let exact = active.exact_case().then_some(active.needle.as_str());
        let mut out = Vec::new();
        for selection in active.inner.matches(&self.terminal)? {
            if let Some(needle) = exact
                && selection_text(&self.terminal, &selection)? != needle
            {
                continue;
            }
            if let Some(found) = to_match(&self.terminal, &selection)? {
                out.push(found);
            }
        }
        out.sort_by_key(|m| m.start);
        Ok(out)
    }

    /// Rola a viewport até a linha absoluta `row`, centralizando-a, se ela
    /// não estiver visível. Linha visível não mexe no scroll.
    pub fn scroll_to_row(&mut self, row: u64) -> Result<(), TermError> {
        let bar = self.scrollbar()?;
        if row >= bar.offset && row < bar.offset + bar.len {
            return Ok(());
        }
        let top = row.saturating_sub(bar.len / 2);
        let top = usize::try_from(top).unwrap_or(usize::MAX);
        self.terminal.scroll_viewport(ScrollViewport::Row(top));
        Ok(())
    }
}

fn selection_text(terminal: &Terminal, selection: &Selection<'_>) -> Result<String, TermError> {
    let options = FormatOptions::new()
        .with_unwrap(true)
        .with_selection(selection);
    let bytes = terminal.format_selection_alloc(options)?;
    Ok(bytes.map_or_else(String::new, |b| String::from_utf8_lossy(&b).into_owned()))
}

fn to_match(
    terminal: &Terminal,
    selection: &Selection<'_>,
) -> Result<Option<SearchMatch>, TermError> {
    let (Some(a), Some(b)) = (
        screen_pos(terminal, &selection.start())?,
        screen_pos(terminal, &selection.end())?,
    ) else {
        return Ok(None);
    };
    let (start, mut end) = if a <= b { (a, b) } else { (b, a) };
    let last = if a <= b {
        selection.end()
    } else {
        selection.start()
    };
    if last.cell()?.wide()? == CellWide::Wide {
        end.col = end.col.saturating_add(1);
    }
    Ok(Some(SearchMatch { start, end }))
}

fn screen_pos(terminal: &Terminal, at: &GridRef<'_>) -> Result<Option<SearchPos>, TermError> {
    Ok(terminal
        .point_from_grid_ref(at, PointSpace::Screen)?
        .map(|p| SearchPos {
            row: u64::from(p.y),
            col: p.x,
        }))
}

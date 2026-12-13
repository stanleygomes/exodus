//! Estado da barra de busca, sem GPUI: texto, ocorrências, a atual, a
//! contagem e os trechos a destacar na viewport. Testável sem janela.

use exodus_term::{SearchMatch, SearchOptions, SearchPos};

/// Um trecho destacado numa linha da viewport.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    /// Linha da viewport.
    pub row: u16,
    /// Primeira coluna.
    pub col: u16,
    /// Colunas.
    pub len: u16,
    /// É a ocorrência atual (cor diferente).
    pub current: bool,
}

/// A barra de busca de um terminal.
#[derive(Debug, Default)]
pub struct FindState {
    open: bool,
    query: String,
    case_sensitive: bool,
    /// Da mais antiga à mais nova (como o `Term` devolve).
    matches: Vec<SearchMatch>,
    current: Option<usize>,
    /// Ainda procurando (histórico grande).
    running: bool,
}

impl FindState {
    /// A barra está aberta.
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.open
    }

    /// Abre a barra (o texto anterior fica para a próxima busca).
    pub fn open(&mut self) {
        self.open = true;
    }

    /// Fecha e esquece as ocorrências (o texto fica para a próxima vez).
    pub fn close(&mut self) {
        self.open = false;
        self.matches.clear();
        self.current = None;
        self.running = false;
    }

    /// Texto procurado.
    #[must_use]
    pub fn query(&self) -> &str {
        &self.query
    }

    /// Troca o texto; `true` se mudou (recomeçar a busca).
    pub fn set_query(&mut self, text: &str) -> bool {
        // Só a primeira linha: a busca é por linha.
        let line = text.lines().next().unwrap_or("");
        if line == self.query {
            return false;
        }
        line.clone_into(&mut self.query);
        self.restart();
        true
    }

    /// Acrescenta texto digitado.
    pub fn push(&mut self, text: &str) -> bool {
        let joined = format!("{}{text}", self.query);
        self.set_query(&joined)
    }

    /// Apaga o último caractere.
    pub fn backspace(&mut self) -> bool {
        let mut text = self.query.clone();
        text.pop().is_some() && self.set_query(&text)
    }

    /// Liga/desliga maiúsculas exatas.
    pub fn toggle_case(&mut self) {
        self.case_sensitive = !self.case_sensitive;
        self.restart();
    }

    /// Diferencia maiúsculas.
    #[must_use]
    pub const fn case_sensitive(&self) -> bool {
        self.case_sensitive
    }

    /// Opções para o `Term`.
    #[must_use]
    pub const fn options(&self) -> SearchOptions {
        SearchOptions {
            case_sensitive: self.case_sensitive,
        }
    }

    fn restart(&mut self) {
        self.matches.clear();
        self.current = None;
    }

    /// Marca se a busca ainda está andando.
    pub fn set_running(&mut self, running: bool) {
        self.running = running;
    }

    /// Ocorrências novas do `Term`. A atual continua a mesma (pela
    /// posição); sem atual, vira a mais nova. Devolve a atual quando ela
    /// acabou de ser escolhida (para rolar até ela), `None` se nada mudou.
    pub fn apply_matches(&mut self, matches: Vec<SearchMatch>) -> Option<SearchMatch> {
        let kept = self.current_match().map(|m| m.start);
        self.matches = matches;
        match kept {
            Some(start) => {
                self.current = self.nearest(start);
                None
            }
            None => {
                self.current = self.matches.len().checked_sub(1);
                self.current_match()
            }
        }
    }

    fn nearest(&self, start: SearchPos) -> Option<usize> {
        if self.matches.is_empty() {
            return None;
        }
        let at = self.matches.partition_point(|m| m.start < start);
        Some(at.min(self.matches.len() - 1))
    }

    /// Vai para a próxima (mais antiga, para cima; dá a volta).
    pub fn older(&mut self) -> Option<SearchMatch> {
        let len = self.matches.len();
        let i = self.current?;
        self.current = Some((i + len - 1) % len);
        self.current_match()
    }

    /// Vai para a anterior (mais nova, para baixo; dá a volta).
    pub fn newer(&mut self) -> Option<SearchMatch> {
        let len = self.matches.len();
        let i = self.current?;
        self.current = Some((i + 1) % len);
        self.current_match()
    }

    /// A ocorrência atual.
    #[must_use]
    pub fn current_match(&self) -> Option<SearchMatch> {
        self.matches.get(self.current?).copied()
    }

    /// "3 de 17" (1 = a mais nova, a primeira que aparece); vazio sem
    /// texto; "…" enquanto procura.
    #[must_use]
    pub fn counter(&self) -> String {
        if self.query.is_empty() {
            return String::new();
        }
        let more = if self.running { "…" } else { "" };
        let total = self.matches.len();
        match self.current {
            Some(i) => format!(
                "{}{more}",
                t!("find.counter", current = total - i, total = total)
            ),
            None if self.running => "…".to_owned(),
            None => t!("terminal.find.none").to_owned(),
        }
    }

    /// Trechos a destacar na viewport que começa na linha absoluta
    /// `offset`, com `rows` linhas de `cols` colunas.
    #[must_use]
    pub fn spans(&self, offset: u64, rows: u16, cols: u16) -> Vec<Span> {
        let mut out = Vec::new();
        if !self.open || cols == 0 {
            return out;
        }
        let bottom = offset + u64::from(rows);
        let first = self.matches.partition_point(|m| m.end.row < offset);
        for (i, m) in self.matches.iter().enumerate().skip(first) {
            if m.start.row >= bottom {
                break;
            }
            let current = self.current == Some(i);
            for row in m.start.row.max(offset)..=m.end.row.min(bottom - 1) {
                let from = if row == m.start.row { m.start.col } else { 0 };
                let to = if row == m.end.row {
                    m.end.col
                } else {
                    cols - 1
                };
                let Ok(y) = u16::try_from(row - offset) else {
                    continue;
                };
                out.push(Span {
                    row: y,
                    col: from,
                    len: to.saturating_sub(from) + 1,
                    current,
                });
            }
        }
        out
    }
}

#[cfg(test)]
mod tests;

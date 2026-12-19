//! O histórico com grafo, sem GPUI: páginas do `log_page` acumuladas,
//! quando pedir a próxima (rolagem infinita) e a data relativa.

use exodus_core::git::{GraphCommit, LogCursor};

/// Commits por página.
pub const PAGE: usize = 200;
/// Pede a próxima página quando faltam menos que isto para o fim.
const PREFETCH: usize = 60;

/// O histórico carregado até agora.
#[derive(Debug, Default)]
pub struct History {
    /// Commits na ordem da tela (mais novo em cima).
    pub commits: Vec<GraphCommit>,
    /// Onde parou (`None` enquanto uma página está sendo lida).
    cursor: Option<LogCursor>,
    /// Lendo uma página agora.
    loading: bool,
    /// Chegou ao primeiro commit.
    finished: bool,
    /// Identidade desta leitura: página de um histórico já descartado
    /// (commit no meio da rolagem) é ignorada.
    id: u64,
}

static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

impl History {
    /// Histórico vazio, pronto para a primeira página.
    #[must_use]
    pub fn new() -> Self {
        Self {
            cursor: Some(LogCursor::new()),
            id: NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            ..Self::default()
        }
    }

    /// Identidade desta leitura.
    #[must_use]
    pub const fn id(&self) -> u64 {
        self.id
    }

    /// Pega o cursor para ler a próxima página, se for hora: nada lendo,
    /// não acabou e `visible_end` (última linha na tela) perto do fim.
    pub fn take_cursor(&mut self, visible_end: usize) -> Option<LogCursor> {
        if self.loading || self.finished || visible_end + PREFETCH < self.commits.len() {
            return None;
        }
        let cursor = self.cursor.take()?;
        self.loading = true;
        Some(cursor)
    }

    /// A página lida volta com o cursor avançado.
    pub fn push_page(&mut self, cursor: LogCursor, page: Vec<GraphCommit>) {
        self.finished = cursor.is_finished();
        self.cursor = Some(cursor);
        self.commits.extend(page);
        self.loading = false;
    }

    /// A leitura falhou: libera para tentar de novo.
    pub fn page_failed(&mut self, cursor: LogCursor) {
        self.cursor = Some(cursor);
        self.loading = false;
        self.finished = true;
    }

    /// Lendo agora.
    #[must_use]
    pub const fn loading(&self) -> bool {
        self.loading
    }

    /// Maior número de colunas do grafo (largura da área do desenho).
    #[must_use]
    pub fn max_columns(&self) -> usize {
        self.commits
            .iter()
            .map(|c| c.graph.columns)
            .max()
            .unwrap_or(1)
    }
}

/// "agora", "há 5 min", "há 3 h", "há 2 dias", "há 4 meses", "há 2 anos".
#[must_use]
pub fn relative(timestamp: i64, now: i64) -> String {
    match span(now - timestamp) {
        Some(time) => t!("time.ago", time = time),
        None => t!("time.now").to_owned(),
    }
}

/// Como [`relative`], mas também para o futuro: "em 2 h".
#[must_use]
pub fn from_now(timestamp: i64, now: i64) -> String {
    match span(timestamp - now) {
        Some(time) => t!("time.in", time = time),
        None => relative(timestamp, now),
    }
}

/// "5 min", "3 h", "2 dias"…; `None` abaixo de um minuto (ou negativo).
fn span(secs: i64) -> Option<String> {
    Some(match secs {
        ..60 => return None,
        60..3_600 => tp!("time.minutes", secs / 60),
        3_600..86_400 => tp!("time.hours_only", secs / 3_600),
        86_400..2_592_000 => tp!("time.days", secs / 86_400),
        2_592_000..31_536_000 => tp!("time.months", secs / 2_592_000),
        _ => tp!("time.years", secs / 31_536_000),
    })
}

/// Data e hora locais de um instante Unix: `2026-12-19 07:34`.
#[must_use]
pub fn local_time(secs: i64) -> Option<String> {
    let zoned = jiff::Timestamp::from_second(secs)
        .ok()?
        .to_zoned(jiff::tz::TimeZone::system());
    Some(zoned.strftime("%Y-%m-%d %H:%M").to_string()) // no-i18n: formato de data
}

/// Agora em segundos Unix.
#[must_use]
pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tempo_relativo() {
        assert_eq!(relative(100, 130), "agora");
        assert_eq!(relative(0, 300), "há 5 min");
        assert_eq!(relative(0, 7_200), "há 2 h");
        assert_eq!(relative(0, 86_400), "há 1 dia");
        assert_eq!(relative(0, 3 * 86_400), "há 3 dias");
        assert_eq!(relative(0, 2_592_000), "há 1 mês");
        assert_eq!(relative(0, 2 * 31_536_000), "há 2 anos");
        assert_eq!(from_now(7_200, 0), "em 2 h");
        assert_eq!(from_now(0, 3 * 86_400), "há 3 dias");
    }

    #[test]
    fn so_pede_pagina_perto_do_fim_e_uma_por_vez() {
        let mut h = History::new();
        let c = h.take_cursor(0).unwrap();
        assert!(h.take_cursor(0).is_none(), "uma leitura por vez");
        h.push_page(c, Vec::new());
        assert!(!h.loading());
    }
}

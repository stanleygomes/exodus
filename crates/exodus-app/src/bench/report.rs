//! Linhas da tabela números × metas (markdown, no stdout).

use std::io::Write;
use std::time::Duration;

use crate::trace::{Summary, summarize};

/// Uma linha da tabela.
pub struct Row {
    /// Nome da métrica.
    pub name: String,
    /// Valor medido.
    pub value: String,
    /// Meta (texto).
    pub goal: &'static str,
    /// Dentro da meta? `None` = sem meta numérica.
    pub ok: Option<bool>,
}

/// Milissegundos com duas casas.
#[must_use]
pub fn ms(d: Duration) -> String {
    format!("{:.2}", d.as_secs_f64() * 1000.0)
}

/// Resumo p50/p99/max de `samples`.
#[must_use]
pub fn stats(mut samples: Vec<Duration>) -> Option<Summary> {
    summarize(&mut samples)
}

impl Row {
    /// Linha de tempo "p50 / p99 / max (n)" com meta no p99.
    #[must_use]
    pub fn timing(name: &str, s: Option<Summary>, goal: &'static str, limit_ms: f64) -> Self {
        let Some(s) = s else {
            return Self::plain(name, "sem amostras", goal, Some(false));
        };
        let ok = s.p99.as_secs_f64() * 1000.0 <= limit_ms;
        let value = format!(
            "p50 {} / p99 {} / max {} ms ({} quadros)",
            ms(s.p50),
            ms(s.p99),
            ms(s.max),
            s.frames
        );
        let ok = limit_ms.is_finite().then_some(ok);
        Self::plain(name, &value, goal, ok)
    }

    /// Linha qualquer.
    #[must_use]
    pub fn plain(name: &str, value: &str, goal: &'static str, ok: Option<bool>) -> Self {
        Self {
            name: name.to_owned(),
            value: value.to_owned(),
            goal,
            ok,
        }
    }

    fn markdown(&self) -> String {
        let state = match self.ok {
            Some(true) => "ok",
            Some(false) => "acima da meta",
            None => "sem meta",
        };
        format!(
            "| {} | {} | {} | {state} |\n",
            self.name, self.value, self.goal
        )
    }
}

/// Escreve a tabela no stdout.
pub fn print(rows: &[Row]) {
    let mut out =
        String::from("| Métrica | Medido | Meta | Situação |\n| --- | --- | --- | --- |\n");
    for r in rows {
        out.push_str(&r.markdown());
    }
    let mut stdout = std::io::stdout().lock();
    let _ = stdout.write_all(out.as_bytes());
    let _ = stdout.flush();
}

/// Escreve uma linha crua no stdout.
pub fn line(text: &str) {
    let mut stdout = std::io::stdout().lock();
    let _ = writeln!(stdout, "{text}");
}

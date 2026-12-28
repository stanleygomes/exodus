//! A caixa da mensagem de commit sem GPUI: o realce que pinta de
//! vermelho o que passa de 72 colunas em cada linha (e a segunda linha
//! se não estiver vazia) e o texto do contador.

use exodus_core::git::{MESSAGE_LIMIT, check_message};

use crate::text_edit::buffer::Buffer;
use crate::text_edit::highlight::{Highlighter, Span, SpanStyle};

/// Texto além do limite.
const OVER: SpanStyle = SpanStyle {
    color: Some(0xffb4_b4ff),
    bold: false,
    italic: false,
    background: Some(0xef44_4440),
};

/// Pinta o excesso de cada linha.
#[derive(Debug, Clone, Copy, Default)]
pub struct LimitMarks;

/// Byte onde a linha passa do limite (`None` se cabe).
#[must_use]
pub fn overflow_at(line: &str) -> Option<usize> {
    line.char_indices().nth(MESSAGE_LIMIT).map(|(i, _)| i)
}

impl Highlighter for LimitMarks {
    fn highlight(&self, buffer: &Buffer) -> Vec<Vec<Span>> {
        (0..buffer.line_count())
            .map(|n| {
                let line = buffer.line(n);
                let start = if n == 1 { Some(0) } else { overflow_at(&line) };
                start
                    .filter(|&s| s < line.len())
                    .map(|s| {
                        vec![Span {
                            range: s..line.len(),
                            style: OVER,
                        }]
                    })
                    .unwrap_or_default()
            })
            .collect()
    }
}

/// O contador embaixo da caixa: texto e se é aviso.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Counter {
    /// "54/72", "80/72 · linha 3 longa"... (vazio: não mostra).
    pub text: String,
    /// Algo fora da regra (vermelho).
    pub warn: bool,
}

/// O contador só aparece a partir daqui (antes, é ruído na caixa).
pub const SHOW_FROM: usize = 50;

/// O contador da mensagem (texto vazio enquanto o assunto é curto e não
/// há aviso).
#[must_use]
pub fn counter(message: &str) -> Counter {
    let report = check_message(message, MESSAGE_LIMIT);
    let mut text = format!("{}/{MESSAGE_LIMIT}", report.subject_len);
    let others: Vec<String> = report
        .too_long
        .iter()
        .filter(|&&l| l > 0)
        .map(|l| (l + 1).to_string())
        .collect();
    if !others.is_empty() {
        text.push_str(" · ");
        text.push_str(&tp!(
            "git.message.long_lines",
            others.len(),
            lines = others.join(", ")
        ));
    }
    let second_filled = message.lines().nth(1).is_some_and(|l| !l.trim().is_empty());
    if second_filled {
        text.push_str(" · ");
        text.push_str(t!("git.message.line2_empty"));
    }
    let warn = !report.too_long.is_empty() || second_filled;
    if !warn && report.subject_len < SHOW_FROM {
        text.clear();
    }
    Counter { text, warn }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contador_e_excesso() {
        assert_eq!(
            counter("feat: x"),
            Counter {
                text: String::new(),
                warn: false
            }
        );
        assert_eq!(counter(&"b".repeat(55)).text, "55/72");
        let long = "a".repeat(80);
        let c = counter(&format!("ok\n\n{long}"));
        assert!(c.warn);
        assert_eq!(c.text, "2/72 · linha 3 longa");
        assert!(counter("x\ny").text.contains("linha 2 vazia"));
        let spans = LimitMarks.highlight(&Buffer::new(&format!("{long}\n\nok")));
        assert_eq!(spans[0][0].range, 72..80);
        assert!(spans[2].is_empty());
    }
}

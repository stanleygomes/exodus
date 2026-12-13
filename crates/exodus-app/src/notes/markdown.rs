//! Realce leve de Markdown no editor das notas, linha a linha e sem
//! esconder a sintaxe: títulos, negrito/itálico, código (inline e em
//! bloco), listas, citações e links. Os marcadores ficam apagados, o
//! conteúdo ganha a cor/peso. Sem GPUI.

use std::ops::Range;

use crate::text_edit::buffer::Buffer;
use crate::text_edit::highlight::{Highlighter, Span, SpanStyle};

/// Cores do realce (`0xRRGGBBAA`).
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    /// Marcadores (`#`, `**`, `` ` ``, `[](...)`).
    pub syntax: u32,
    /// Títulos.
    pub heading: u32,
    /// Código.
    pub code: u32,
    /// Fundo do código.
    pub code_bg: u32,
    /// Texto de link.
    pub link: u32,
    /// Citação.
    pub quote: u32,
    /// Marcador de lista.
    pub list: u32,
}

/// Paleta do tema escuro.
pub const DARK: Palette = Palette {
    syntax: 0xffff_ff59,
    heading: 0x93c5_fdff,
    code: 0xf0ab_fcff,
    code_bg: 0xffff_ff0f,
    link: 0x60a5_faff,
    quote: 0xa3a3_a3ff,
    list: 0x3b82_f6ff,
};

/// O realce de Markdown.
#[derive(Debug, Clone, Copy)]
pub struct Markdown {
    /// Cores.
    pub palette: Palette,
}

impl Default for Markdown {
    fn default() -> Self {
        Self { palette: DARK }
    }
}

impl Highlighter for Markdown {
    fn highlight(&self, buffer: &Buffer) -> Vec<Vec<Span>> {
        let mut fence: Option<char> = None;
        (0..buffer.line_count())
            .map(|n| {
                let line = buffer.line(n);
                self.line(&line, &mut fence)
            })
            .collect()
    }
}

impl Markdown {
    fn color(color: u32) -> SpanStyle {
        SpanStyle {
            color: Some(color),
            ..SpanStyle::default()
        }
    }

    fn code_style(&self) -> SpanStyle {
        SpanStyle {
            background: Some(self.palette.code_bg),
            ..Self::color(self.palette.code)
        }
    }

    /// Os trechos de uma linha; `fence` guarda o bloco de código aberto.
    #[must_use]
    pub fn line(&self, line: &str, fence: &mut Option<char>) -> Vec<Span> {
        let trimmed = line.trim_start();
        let indent = line.len() - trimmed.len();
        let whole = |style| vec![span(0..line.len(), style)];
        let mark = trimmed.chars().next().filter(|c| *c == '`' || *c == '~');
        if let Some(open) = *fence {
            if mark == Some(open) && trimmed.starts_with(&String::from(open).repeat(3)) {
                *fence = None;
            }
            return whole(self.code_style());
        }
        if let Some(m) = mark
            && trimmed.starts_with(&String::from(m).repeat(3))
        {
            *fence = Some(m);
            return whole(self.code_style());
        }
        if line.is_empty() {
            return Vec::new();
        }
        if let Some(level) = heading_level(trimmed) {
            let end = indent + level;
            let mut out = vec![span(0..end, Self::color(self.palette.syntax))];
            let style = SpanStyle {
                bold: true,
                ..Self::color(self.palette.heading)
            };
            out.push(span(end..line.len(), style));
            return out;
        }
        self.block(line, indent, trimmed)
    }

    /// Citação, item de lista ou parágrafo (com realce inline).
    fn block(&self, line: &str, indent: usize, trimmed: &str) -> Vec<Span> {
        if trimmed.starts_with('>') {
            let style = SpanStyle {
                italic: true,
                ..Self::color(self.palette.quote)
            };
            return vec![
                span(indent..indent + 1, Self::color(self.palette.syntax)),
                span(indent + 1..line.len(), style),
            ];
        }
        let mut out = Vec::new();
        let mut start = 0;
        if let Some(len) = list_marker(trimmed) {
            out.push(span(indent..indent + len, Self::color(self.palette.list)));
            start = indent + len;
        }
        self.inline(line, start, &mut out);
        out
    }

    /// Código inline, negrito/itálico e links a partir de `from`.
    fn inline(&self, line: &str, from: usize, out: &mut Vec<Span>) {
        let bytes = line.as_bytes();
        let mut i = from;
        while i < bytes.len() {
            let next = match bytes[i] {
                b'`' => self.code_span(line, i, out),
                b'*' | b'_' => self.emphasis(line, i, out),
                b'[' => self.link(line, i, out),
                _ => None,
            };
            i = next.unwrap_or_else(|| next_char(line, i));
        }
    }

    fn code_span(&self, line: &str, at: usize, out: &mut Vec<Span>) -> Option<usize> {
        let close = line[at + 1..].find('`')? + at + 1;
        out.push(span(at..close + 1, self.code_style()));
        Some(close + 1)
    }

    fn emphasis(&self, line: &str, at: usize, out: &mut Vec<Span>) -> Option<usize> {
        let bytes = line.as_bytes();
        let d = bytes[at];
        // `snake_case`: sublinhado no meio da palavra não é ênfase.
        if d == b'_' && at > 0 && bytes[at - 1].is_ascii_alphanumeric() {
            return None;
        }
        let n = if bytes.get(at + 1) == Some(&d) { 2 } else { 1 };
        let delim = &line[at..at + n];
        let body = at + n;
        if bytes.get(body).is_none_or(u8::is_ascii_whitespace) {
            return None;
        }
        let after = next_char(line, body);
        let close = line[after..].find(delim)? + after;
        let style = SpanStyle {
            bold: n == 2,
            italic: n == 1,
            ..SpanStyle::default()
        };
        let dim = Self::color(self.palette.syntax);
        out.push(span(at..body, dim));
        out.push(span(body..close, style));
        out.push(span(close..close + n, dim));
        Some(close + n)
    }

    fn link(&self, line: &str, at: usize, out: &mut Vec<Span>) -> Option<usize> {
        let mid = line[at..].find("](")? + at;
        let end = line[mid..].find(')')? + mid;
        let dim = Self::color(self.palette.syntax);
        out.push(span(at..at + 1, dim));
        out.push(span(at + 1..mid, Self::color(self.palette.link)));
        out.push(span(mid..end + 1, dim));
        Some(end + 1)
    }
}

fn span(range: Range<usize>, style: SpanStyle) -> Span {
    Span { range, style }
}

fn next_char(line: &str, i: usize) -> usize {
    line[i..]
        .chars()
        .next()
        .map_or(line.len(), |c| i + c.len_utf8())
}

/// `## título` → 2 (com o espaço: o marcador vai até ele).
fn heading_level(trimmed: &str) -> Option<usize> {
    let hashes = trimmed.bytes().take_while(|b| *b == b'#').count();
    let ok = (1..=6).contains(&hashes) && trimmed[hashes..].starts_with([' ', '\t']);
    ok.then_some(hashes + 1)
}

/// Tamanho do marcador de lista (`- `, `* `, `+ `, `1. `, `2) `).
fn list_marker(trimmed: &str) -> Option<usize> {
    let bytes = trimmed.as_bytes();
    let digits = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
    let len = match bytes.first()? {
        b'-' | b'*' | b'+' => 1,
        _ if (1..=9).contains(&digits) && matches!(bytes.get(digits), Some(b'.' | b')')) => {
            digits + 1
        }
        _ => return None,
    };
    (bytes.get(len) == Some(&b' ')).then_some(len + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(text: &str) -> Vec<Vec<(String, SpanStyle)>> {
        let b = Buffer::new(text);
        let spans = Markdown::default().highlight(&b);
        spans
            .iter()
            .enumerate()
            .map(|(n, line)| {
                let l = b.line(n);
                line.iter()
                    .map(|s| (l[s.range.clone()].to_owned(), s.style))
                    .collect()
            })
            .collect()
    }

    fn texts(text: &str) -> Vec<Vec<String>> {
        parts(text)
            .into_iter()
            .map(|l| l.into_iter().map(|(t, _)| t).collect())
            .collect()
    }

    #[test]
    fn titulo_lista_e_citacao() {
        let t = texts("## Título\n- item *x*\n> frase\n12. doze");
        assert_eq!(t[0], ["## ", "Título"]);
        assert_eq!(t[1], ["- ", "*", "x", "*"]);
        assert_eq!(t[2], [">", " frase"]);
        assert_eq!(t[3], ["12. "]);
        assert!(parts("# a")[0][1].1.bold);
    }

    #[test]
    fn inline_sem_esconder_a_sintaxe() {
        let t = texts("a **b** `c` [d](http://e) snake_case_x _i_");
        assert_eq!(
            t[0],
            [
                "**",
                "b",
                "**",
                "`c`",
                "[",
                "d",
                "](http://e)",
                "_",
                "i",
                "_"
            ]
        );
        let p = parts("**b**");
        assert!(p[0][1].1.bold && !p[0][1].1.italic);
    }

    #[test]
    fn bloco_de_codigo_pinta_tudo_ate_fechar() {
        let t = texts("```rust\nlet *a* = 1;\n```\n*fora*");
        assert_eq!(t[0], ["```rust"]);
        assert_eq!(t[1], ["let *a* = 1;"]);
        assert_eq!(t[2], ["```"]);
        assert_eq!(t[3], ["*", "fora", "*"]);
    }

    #[test]
    fn marcador_sem_fechar_e_utf8_nao_quebram() {
        assert_eq!(texts("`aberto e ção **x")[0], Vec::<String>::new());
        assert_eq!(texts("#semespaço")[0], Vec::<String>::new());
        assert_eq!(texts("ã [só](ü)")[0], ["[", "só", "](ü)"]);
        assert_eq!(texts("*ção*")[0], ["*", "ção", "*"]);
    }
}

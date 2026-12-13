//! Realce: quem usa o editor diz a cor de cada trecho de cada linha
//! (Markdown nas notas; tree-sitter no editor de arquivos). Sem GPUI.
//!
//! Dois jeitos: [`Highlighter::highlight`] realça o texto todo a cada
//! mudança (bom para notas); o editor de código usa
//! [`Highlighter::edited`] (as trocas do diário, para reparsear só o que
//! mudou) e [`Highlighter::visible`] (só as linhas na tela).

use std::ops::Range;

use super::buffer::{Buffer, Change};

/// Aparência de um trecho.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SpanStyle {
    /// Cor do texto (`0xRRGGBBAA`); `None` = a padrão.
    pub color: Option<u32>,
    /// Negrito.
    pub bold: bool,
    /// Itálico.
    pub italic: bool,
    /// Fundo (`0xRRGGBBAA`).
    pub background: Option<u32>,
}

/// Um trecho realçado, em bytes **relativos ao começo da linha lógica**.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    /// Bytes na linha.
    pub range: Range<usize>,
    /// Aparência.
    pub style: SpanStyle,
}

/// Dá os trechos de cada linha lógica: um `Vec` por linha, em ordem e
/// sem sobreposição (o que sobrar de cada linha usa o estilo padrão).
pub trait Highlighter {
    /// Realça o texto todo (chamado quando o texto muda).
    fn highlight(&self, _buffer: &Buffer) -> Vec<Vec<Span>> {
        Vec::new()
    }

    /// O texto mudou com estas trocas (em ordem). Realce incremental.
    fn edited(&mut self, _buffer: &Buffer, _changes: &[Change]) {}

    /// Realça só as linhas `lines` (um `Vec` por linha, a partir de
    /// `lines.start`); `None` = este realce usa [`Self::highlight`].
    fn visible(&mut self, _buffer: &Buffer, _lines: Range<usize>) -> Option<Vec<Vec<Span>>> {
        None
    }
}

/// Sem realce.
#[derive(Debug, Clone, Copy, Default)]
pub struct Plain;

impl Highlighter for Plain {}

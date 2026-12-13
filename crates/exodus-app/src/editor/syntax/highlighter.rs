//! Realce com tree-sitter, incremental: cada troca do diário vira um
//! `InputEdit` na árvore e o parse seguinte reaproveita o resto (só
//! quando a tela vai desenhar); a consulta roda só no trecho das linhas
//! visíveis.

use std::ops::Range;

use tree_sitter::{
    InputEdit, Node, Parser, Point, QueryCursor, StreamingIterator, TextProvider, Tree,
};

use super::grammar::Grammar;
use super::kind::{SyntaxTheme, TokenKind};
use crate::text_edit::buffer::{Buffer, Change};
use crate::text_edit::highlight::{Highlighter, Span};

/// Acima disto o arquivo fica sem realce (o parse inicial demoraria).
pub const MAX_HIGHLIGHT_BYTES: usize = 4 * 1024 * 1024;
/// Trecho visível máximo consultado de uma vez (linha minificada enorme).
const MAX_WINDOW_BYTES: usize = 512 * 1024;

/// Um token: bytes relativos à linha e o tipo.
pub type Token = (Range<usize>, TokenKind);

/// O realce de um arquivo.
pub struct TreeSitter {
    grammar: &'static Grammar,
    parser: Parser,
    tree: Option<Tree>,
    dirty: bool,
    theme: SyntaxTheme,
    /// Parses feitos (teste: um por mudança, não por quadro).
    pub parses: usize,
}

impl TreeSitter {
    /// Realce com a gramática dada; `None` se o parser não aceitar a
    /// versão dela.
    pub fn new(grammar: &'static Grammar, theme: SyntaxTheme) -> Option<Self> {
        let mut parser = Parser::new();
        if let Err(e) = parser.set_language(&grammar.language) {
            tracing::warn!(error = %e, "gramática incompatível");
            return None;
        }
        Some(Self {
            grammar,
            parser,
            tree: None,
            dirty: true,
            theme,
            parses: 0,
        })
    }

    /// Faz o primeiro parse agora (numa tarefa de fundo).
    pub fn prime(&mut self, buffer: &Buffer) {
        let _ = self.ensure_parsed(buffer);
    }

    /// Esquece a árvore: o texto mudou sem as trocas chegarem aqui.
    pub fn invalidate(&mut self) {
        self.tree = None;
        self.dirty = true;
    }

    /// Troca as cores (tema novo).
    pub fn set_theme(&mut self, theme: SyntaxTheme) {
        self.theme = theme;
    }

    fn ensure_parsed(&mut self, buffer: &Buffer) -> Option<&Tree> {
        if buffer.len() > MAX_HIGHLIGHT_BYTES {
            return None;
        }
        if self.dirty || self.tree.is_none() {
            let mut read = |byte: usize, _: Point| buffer.chunk_from(byte);
            let tree = self
                .parser
                .parse_with_options(&mut read, self.tree.as_ref(), None);
            self.tree = tree;
            self.dirty = false;
            self.parses += 1;
        }
        self.tree.as_ref()
    }

    /// Os tokens das linhas `lines` (um `Vec` por linha, a partir de
    /// `lines.start`).
    pub fn tokens(&mut self, buffer: &Buffer, lines: Range<usize>) -> Vec<Vec<Token>> {
        let count = lines.len();
        let grammar = self.grammar;
        let Some(tree) = self.ensure_parsed(buffer) else {
            return vec![Vec::new(); count];
        };
        let start = buffer.line_start(lines.start);
        let end = buffer.line_start(lines.end).min(start + MAX_WINDOW_BYTES);
        let mut paint: Vec<Option<TokenKind>> = vec![None; end - start];
        for (s, e, kind) in captures(grammar, tree.root_node(), buffer, start..end) {
            let (s, e) = (s.max(start) - start, e.min(end).saturating_sub(start));
            if s < e {
                paint[s..e].fill(Some(kind));
            }
        }
        lines
            .map(|line| {
                let r = buffer.line_range(line);
                let (a, b) = (
                    r.start.max(start) - start,
                    r.end.min(end).max(start) - start,
                );
                runs(&paint[a.min(b)..b], r.start.max(start) - r.start)
            })
            .collect()
    }
}

/// Capturas no trecho, na ordem de pintar: as maiores primeiro (o nó de
/// dentro vence) e, no mesmo nó, o padrão mais novo por último (vence: as
/// consultas oficiais põem o geral antes do específico).
fn captures(
    grammar: &Grammar,
    root: Node<'_>,
    buffer: &Buffer,
    range: Range<usize>,
) -> Vec<(usize, usize, TokenKind)> {
    let mut cursor = QueryCursor::new();
    cursor.set_byte_range(range);
    let mut found = Vec::new();
    let mut it = cursor.captures(&grammar.query, root, RopeText(buffer));
    while let Some((m, i)) = it.next() {
        let c = m.captures()[*i];
        if let Some(kind) = grammar.kinds.get(c.index as usize).copied().flatten() {
            found.push((
                c.node.start_byte(),
                c.node.end_byte(),
                m.pattern_index,
                kind,
            ));
        }
    }
    found.sort_by_key(|(s, e, p, _)| (std::cmp::Reverse(e - s), *p));
    found.into_iter().map(|(s, e, _, k)| (s, e, k)).collect()
}

/// Trechos seguidos de mesmo tipo; `offset` = onde `paint` começa na linha.
fn runs(paint: &[Option<TokenKind>], offset: usize) -> Vec<Token> {
    let mut out: Vec<Token> = Vec::new();
    for (i, k) in paint.iter().enumerate() {
        let Some(k) = *k else { continue };
        let at = offset + i;
        match out.last_mut() {
            Some((r, last)) if *last == k && r.end == at => r.end = at + 1,
            _ => out.push((at..at + 1, k)),
        }
    }
    out
}

/// O texto de um nó, em pedaços da rope (para os predicados `#eq?`).
struct RopeText<'a>(&'a Buffer);

impl<'a> TextProvider<&'a [u8]> for RopeText<'a> {
    type I = Box<dyn Iterator<Item = &'a [u8]> + 'a>;

    fn text(&mut self, node: Node<'_>) -> Self::I {
        Box::new(self.0.chunks_in(node.byte_range()))
    }
}

fn point(p: (usize, usize)) -> Point {
    Point::new(p.0, p.1)
}

impl Highlighter for TreeSitter {
    fn edited(&mut self, _: &Buffer, changes: &[Change]) {
        if let Some(tree) = &mut self.tree {
            for c in changes {
                tree.edit(&InputEdit {
                    start_byte: c.start,
                    old_end_byte: c.old_end,
                    new_end_byte: c.new_end,
                    start_position: point(c.start_pos),
                    old_end_position: point(c.old_end_pos),
                    new_end_position: point(c.new_end_pos),
                });
            }
        }
        self.dirty = true;
    }

    fn visible(&mut self, buffer: &Buffer, lines: Range<usize>) -> Option<Vec<Vec<Span>>> {
        let tokens = self.tokens(buffer, lines);
        let theme = &self.theme;
        Some(
            tokens
                .into_iter()
                .map(|line| {
                    line.into_iter()
                        .map(|(range, kind)| Span {
                            range,
                            style: theme.style(kind),
                        })
                        .collect()
                })
                .collect(),
        )
    }
}

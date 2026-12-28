//! Markdown em blocos simples de desenhar (título, parágrafo, item de
//! lista, código, linha, tabela), com as marcas de cada trecho (negrito,
//! itálico, código, riscado, link). Sem GPUI.

use std::ops::Range;

use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};

/// Marca de um trecho do texto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// Negrito.
    Bold,
    /// Itálico.
    Italic,
    /// Código.
    Code,
    /// Riscado.
    Strike,
    /// Link.
    Link,
}

/// Texto corrido com marcas e links (em bytes do texto).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Inline {
    /// O texto.
    pub text: String,
    /// As marcas.
    pub marks: Vec<(Range<usize>, Mark)>,
    /// Os links e para onde vão.
    pub links: Vec<(Range<usize>, String)>,
}

/// Um bloco.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    /// Título de nível 1 a 6.
    Heading(u8, Inline),
    /// Parágrafo; `quote` = dentro de citação.
    Para {
        /// O texto.
        text: Inline,
        /// Dentro de `>`.
        quote: bool,
    },
    /// Item de lista.
    Item {
        /// Nível (0 = de fora).
        depth: usize,
        /// "•", "1." ou vazio (continuação do item).
        marker: String,
        /// O texto.
        text: Inline,
    },
    /// Bloco de código.
    Code(String),
    /// Linha horizontal.
    Rule,
    /// Linha de tabela.
    Row {
        /// As células.
        cells: Vec<Inline>,
        /// Cabeçalho.
        head: bool,
    },
}

#[derive(Default)]
struct State {
    out: Vec<Block>,
    cur: Inline,
    open: Vec<(Mark, usize, String)>,
    lists: Vec<Option<u64>>,
    marker: Option<String>,
    quote: usize,
    code: Option<String>,
    cells: Vec<Inline>,
}

/// Os blocos de `src`.
#[must_use]
pub fn parse(src: &str) -> Vec<Block> {
    let opts = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut st = State::default();
    for event in Parser::new_ext(src, opts) {
        st.event(event);
    }
    st.flush_item();
    st.out
}

impl State {
    fn event(&mut self, event: Event<'_>) {
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(t) => match &mut self.code {
                Some(code) => code.push_str(&t),
                None => self.cur.text.push_str(&t),
            },
            Event::Code(t) => {
                let at = self.cur.text.len();
                self.cur.text.push_str(&t);
                self.cur.marks.push((at..self.cur.text.len(), Mark::Code));
            }
            Event::SoftBreak => self.cur.text.push(' '),
            Event::HardBreak => self.cur.text.push('\n'),
            Event::Rule => self.out.push(Block::Rule),
            Event::TaskListMarker(done) => {
                self.cur.text.push_str(if done { "☑ " } else { "☐ " }); // no-i18n: caixinha
            }
            _ => {}
        }
    }

    fn start(&mut self, tag: Tag<'_>) {
        let at = self.cur.text.len();
        match tag {
            Tag::Emphasis => self.open.push((Mark::Italic, at, String::new())),
            Tag::Strong => self.open.push((Mark::Bold, at, String::new())),
            Tag::Strikethrough => self.open.push((Mark::Strike, at, String::new())),
            Tag::Link { dest_url, .. } => self.open.push((Mark::Link, at, dest_url.into_string())),
            Tag::BlockQuote(_) => self.quote += 1,
            Tag::CodeBlock(_) => self.code = Some(String::new()),
            Tag::List(start) => {
                self.flush_item();
                self.lists.push(start);
            }
            Tag::Item => {
                self.flush_item();
                self.marker = Some(self.next_marker());
            }
            Tag::TableHead | Tag::TableRow => self.cells.clear(),
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough | TagEnd::Link => {
                self.close_mark();
            }
            TagEnd::Paragraph if !self.lists.is_empty() => self.flush_item_text(),
            TagEnd::Paragraph => {
                let text = std::mem::take(&mut self.cur);
                self.out.push(Block::Para {
                    text,
                    quote: self.quote > 0,
                });
            }
            TagEnd::Heading(level) => {
                let text = std::mem::take(&mut self.cur);
                self.out.push(Block::Heading(level_num(level), text));
            }
            TagEnd::BlockQuote(_) => self.quote = self.quote.saturating_sub(1),
            TagEnd::CodeBlock => {
                let code = self.code.take().unwrap_or_default();
                self.out
                    .push(Block::Code(code.trim_end_matches('\n').to_owned()));
            }
            TagEnd::List(_) => {
                self.flush_item();
                self.lists.pop();
            }
            TagEnd::Item => self.flush_item(),
            TagEnd::TableCell => self.cells.push(std::mem::take(&mut self.cur)),
            TagEnd::TableHead | TagEnd::TableRow => {
                let cells = std::mem::take(&mut self.cells);
                let head = matches!(tag, TagEnd::TableHead);
                self.out.push(Block::Row { cells, head });
            }
            _ => {}
        }
    }

    fn close_mark(&mut self) {
        let Some((mark, start, url)) = self.open.pop() else {
            return;
        };
        let range = start..self.cur.text.len();
        if mark == Mark::Link {
            self.cur.links.push((range.clone(), url));
        }
        self.cur.marks.push((range, mark));
    }

    fn next_marker(&mut self) -> String {
        match self.lists.last_mut() {
            Some(Some(n)) => {
                let m = format!("{n}.");
                *n += 1;
                m
            }
            _ => "•".to_owned(), // no-i18n: marcador
        }
    }

    /// O item aberto vira bloco (o texto até aqui, mesmo vazio).
    fn flush_item(&mut self) {
        if self.marker.is_some() || !self.cur.text.is_empty() {
            self.flush_item_text();
        }
    }

    fn flush_item_text(&mut self) {
        let text = std::mem::take(&mut self.cur);
        let marker = self.marker.take().unwrap_or_default();
        if text.text.is_empty() && marker.is_empty() {
            return;
        }
        let depth = self.lists.len().saturating_sub(1);
        self.out.push(Block::Item {
            depth,
            marker,
            text,
        });
    }
}

const fn level_num(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(b: &Block) -> &str {
        match b {
            Block::Heading(_, t) | Block::Para { text: t, .. } | Block::Item { text: t, .. } => {
                &t.text
            }
            Block::Code(c) => c,
            _ => "",
        }
    }

    #[test]
    fn blocos_e_marcas() {
        let b = parse(
            "# Oi\n\nUm **forte** e `x` [aqui](http://a).\n\n- a\n  - b\n1. c\n\n```\nfn\n```\n\n---\n> cita\n",
        );
        assert_eq!(
            b[0],
            Block::Heading(
                1,
                Inline {
                    text: "Oi".into(),
                    ..Inline::default()
                }
            )
        );
        let Block::Para {
            text: p,
            quote: false,
        } = &b[1]
        else {
            panic!("{:?}", b[1])
        };
        assert_eq!(p.text, "Um forte e x aqui.");
        assert!(p.marks.contains(&(3..8, Mark::Bold)));
        assert!(p.marks.contains(&(11..12, Mark::Code)));
        assert_eq!(p.links, [(13..17, "http://a".to_owned())]);
        let items: Vec<_> = b
            .iter()
            .filter_map(|x| match x {
                Block::Item {
                    depth,
                    marker,
                    text,
                } => Some((*depth, marker.as_str(), text.text.as_str())),
                _ => None,
            })
            .collect();
        assert_eq!(items, [(0, "•", "a"), (1, "•", "b"), (0, "1.", "c")]);
        assert!(b.iter().any(|x| text(x) == "fn"));
        assert!(b.contains(&Block::Rule));
        assert!(matches!(b.last(), Some(Block::Para { quote: true, .. })));
    }

    #[test]
    fn tabela() {
        let b = parse("| a | b |\n|---|---|\n| 1 | 2 |\n");
        let rows: Vec<_> = b
            .iter()
            .filter_map(|x| match x {
                Block::Row { cells, head } => Some((
                    *head,
                    cells.iter().map(|c| c.text.clone()).collect::<Vec<_>>(),
                )),
                _ => None,
            })
            .collect();
        assert_eq!(
            rows,
            [
                (true, vec!["a".to_owned(), "b".to_owned()]),
                (false, vec!["1".to_owned(), "2".to_owned()])
            ]
        );
    }
}

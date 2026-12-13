//! Prévia da nota: Markdown (`pulldown-cmark`) → blocos simples que a
//! vista desenha com elementos do GPUI (`preview_view.rs`). Títulos,
//! parágrafos, listas, código, citações, links e régua; o resto vira
//! texto. Sem GPUI.

use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};

/// Um pedaço de texto com a mesma aparência.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Inline {
    /// O texto.
    pub text: String,
    /// Negrito.
    pub bold: bool,
    /// Itálico.
    pub italic: bool,
    /// Código.
    pub code: bool,
    /// Destino, se for link.
    pub link: Option<String>,
}

/// Um bloco da prévia.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    /// Título (`level` 1–6).
    Heading {
        /// Nível.
        level: u8,
        /// Conteúdo.
        inlines: Vec<Inline>,
    },
    /// Parágrafo.
    Paragraph(Vec<Inline>),
    /// Item de lista (`depth` 0 = fora de lista aninhada).
    Item {
        /// Aninhamento.
        depth: usize,
        /// `•`, `1.`; vazio no segundo parágrafo do mesmo item.
        marker: String,
        /// Conteúdo.
        inlines: Vec<Inline>,
    },
    /// Bloco de código.
    Code(String),
    /// Citação.
    Quote(Vec<Inline>),
    /// Régua (`---`).
    Rule,
}

/// Monta os blocos.
#[derive(Default)]
struct Builder {
    blocks: Vec<Block>,
    inlines: Vec<Inline>,
    strong: u32,
    emphasis: u32,
    link: Option<String>,
    /// Próximo número de cada lista aberta (`None` = com marcador).
    lists: Vec<Option<u64>>,
    marker: Option<String>,
    quote: u32,
    code: Option<String>,
}

/// Lê o Markdown.
#[must_use]
pub fn parse(markdown: &str) -> Vec<Block> {
    let mut b = Builder::default();
    let options = Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    for event in Parser::new_ext(markdown, options) {
        b.event(event);
    }
    b.flush_text();
    b.blocks
}

impl Builder {
    fn event(&mut self, event: Event<'_>) {
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(t) => self.text(&t, false),
            Event::Code(t) => self.text(&t, true),
            Event::Html(t) | Event::InlineHtml(t) => self.text(&t, false),
            Event::SoftBreak => self.text(" ", false),
            Event::HardBreak => self.text("\n", false),
            Event::Rule => self.blocks.push(Block::Rule),
            Event::TaskListMarker(done) => self.text(if done { "☑ " } else { "☐ " }, false),
            _ => {}
        }
    }

    fn start(&mut self, tag: Tag<'_>) {
        match tag {
            Tag::Strong => self.strong += 1,
            Tag::Emphasis => self.emphasis += 1,
            Tag::Link { dest_url, .. } => self.link = Some(dest_url.into_string()),
            Tag::CodeBlock(_) => self.code = Some(String::new()),
            Tag::BlockQuote(_) => self.quote += 1,
            Tag::List(first) => {
                self.flush_text();
                self.lists.push(first);
            }
            Tag::Item => {
                let marker = match self.lists.last_mut() {
                    Some(Some(n)) => {
                        *n += 1;
                        format!("{}.", *n - 1)
                    }
                    _ => "•".to_owned(),
                };
                self.marker = Some(marker);
            }
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Strong => self.strong = self.strong.saturating_sub(1),
            TagEnd::Emphasis => self.emphasis = self.emphasis.saturating_sub(1),
            TagEnd::Link => self.link = None,
            TagEnd::Heading(level) => {
                let inlines = std::mem::take(&mut self.inlines);
                let level = heading_number(level);
                self.blocks.push(Block::Heading { level, inlines });
            }
            TagEnd::Paragraph | TagEnd::Item | TagEnd::TableRow | TagEnd::HtmlBlock => {
                self.flush_text();
            }
            TagEnd::CodeBlock => {
                let code = self.code.take().unwrap_or_default();
                self.blocks
                    .push(Block::Code(code.trim_end_matches('\n').to_owned()));
            }
            TagEnd::BlockQuote(_) => self.quote = self.quote.saturating_sub(1),
            TagEnd::List(_) => {
                self.flush_text();
                self.lists.pop();
            }
            _ => {}
        }
    }

    fn text(&mut self, text: &str, code: bool) {
        if let Some(block) = self.code.as_mut() {
            block.push_str(text);
            return;
        }
        let inline = Inline {
            text: text.to_owned(),
            bold: self.strong > 0,
            italic: self.emphasis > 0,
            code,
            link: self.link.clone(),
        };
        match self.inlines.last_mut() {
            Some(last) if same_look(last, &inline) => last.text.push_str(text),
            _ => self.inlines.push(inline),
        }
    }

    /// Fecha o texto acumulado no bloco certo (item, citação, parágrafo).
    fn flush_text(&mut self) {
        if self.inlines.is_empty() {
            return;
        }
        let inlines = std::mem::take(&mut self.inlines);
        let block = if !self.lists.is_empty() {
            Block::Item {
                depth: self.lists.len() - 1,
                marker: self.marker.take().unwrap_or_default(),
                inlines,
            }
        } else if self.quote > 0 {
            Block::Quote(inlines)
        } else {
            Block::Paragraph(inlines)
        };
        self.blocks.push(block);
    }
}

fn same_look(a: &Inline, b: &Inline) -> bool {
    a.bold == b.bold && a.italic == b.italic && a.code == b.code && a.link == b.link
}

const fn heading_number(level: HeadingLevel) -> u8 {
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

    fn plain(inlines: &[Inline]) -> String {
        inlines.iter().map(|i| i.text.as_str()).collect()
    }

    #[test]
    fn blocos_basicos() {
        let md = "# Título\n\nUm **forte** e `code`.\n\n- a\n- b\n  1. um\n\n> frase\n\n```\nx = 1\n```\n\n---\n";
        let blocks = parse(md);
        assert!(
            matches!(&blocks[0], Block::Heading { level: 1, inlines } if plain(inlines) == "Título")
        );
        let Block::Paragraph(p) = &blocks[1] else {
            panic!("{blocks:?}")
        };
        assert_eq!(plain(p), "Um forte e code.");
        assert!(p[1].bold && p[3].code);
        assert_eq!(
            blocks[2],
            Block::Item {
                depth: 0,
                marker: "•".into(),
                inlines: vec![Inline {
                    text: "a".into(),
                    ..Inline::default()
                }]
            }
        );
        assert!(matches!(&blocks[4], Block::Item { depth: 1, marker, .. } if marker == "1."));
        assert!(matches!(&blocks[5], Block::Quote(q) if plain(q) == "frase"));
        assert_eq!(blocks[6], Block::Code("x = 1".into()));
        assert_eq!(blocks[7], Block::Rule);
    }

    #[test]
    fn links_e_lista_numerada() {
        let blocks = parse("3. [site](https://x.dev) ok\n4. b");
        let Block::Item {
            marker, inlines, ..
        } = &blocks[0]
        else {
            panic!("{blocks:?}")
        };
        assert_eq!(marker, "3.");
        assert_eq!(inlines[0].link.as_deref(), Some("https://x.dev"));
        assert_eq!(inlines[1].link, None);
        assert!(matches!(&blocks[1], Block::Item { marker, .. } if marker == "4."));
    }
}

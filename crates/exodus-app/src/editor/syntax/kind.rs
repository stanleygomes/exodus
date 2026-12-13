//! Tipo de token (o que a captura do tree-sitter quer dizer) e as cores
//! de cada tipo, tiradas do tema do terminal (a paleta ANSI): mudar o
//! tema muda o realce junto.

use crate::settings::themes::{TermTheme, to_u32};
use crate::text_edit::highlight::SpanStyle;

/// Tipo de token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TokenKind {
    /// Palavra reservada.
    Keyword,
    /// Função, método.
    Function,
    /// Tipo, módulo.
    Type,
    /// Texto entre aspas.
    String,
    /// Escape dentro de texto (`\n`).
    Escape,
    /// Número, booleano, constante.
    Constant,
    /// Comentário.
    Comment,
    /// Campo, propriedade, chave.
    Property,
    /// Variável embutida (`self`, `this`).
    Builtin,
    /// Atributo, rótulo, anotação.
    Attribute,
    /// Tag (HTML, JSX).
    Tag,
    /// Operador.
    Operator,
    /// Pontuação.
    Punctuation,
    /// Título (Markdown).
    Heading,
}

impl TokenKind {
    /// O tipo da captura `@keyword.control`, `@string.special`...
    #[must_use]
    pub fn of_capture(name: &str) -> Option<Self> {
        let exact = match name {
            "string.escape" | "escape" | "string.special.regex" => Some(Self::Escape),
            "variable.builtin" => Some(Self::Builtin),
            "text.title" | "markup.heading" | "title" | "text.strong" => Some(Self::Heading),
            "text.literal" | "markup.raw" => Some(Self::String),
            "text.uri" | "text.reference" | "markup.link" => Some(Self::Property),
            "variable.member" | "variable.other.member" => Some(Self::Property),
            _ => None,
        };
        exact.or_else(|| Self::of_head(name.split('.').next().unwrap_or(name)))
    }

    fn of_head(head: &str) -> Option<Self> {
        Some(match head {
            "keyword" | "conditional" | "repeat" | "include" | "exception" | "storageclass"
            | "define" => Self::Keyword,
            "function" | "method" | "constructor" => Self::Function,
            "type" | "namespace" | "module" => Self::Type,
            "string" | "character" => Self::String,
            "number" | "float" | "boolean" | "constant" => Self::Constant,
            "comment" => Self::Comment,
            "property" | "field" => Self::Property,
            "attribute" | "label" | "annotation" | "decorator" => Self::Attribute,
            "tag" => Self::Tag,
            "operator" => Self::Operator,
            "punctuation" => Self::Punctuation,
            "embedded" => return None,
            _ => return None,
        })
    }
}

/// Cores do realce (`0xRRGGBBAA`).
#[derive(Debug, Clone)]
pub struct SyntaxTheme {
    styles: Vec<(TokenKind, SpanStyle)>,
}

impl SyntaxTheme {
    /// Do tema do terminal: cada tipo pega uma cor da paleta ANSI.
    #[must_use]
    pub fn from_term(theme: &TermTheme) -> Self {
        let c = |i: u8| {
            let rgb = theme.color(i).map_or(to_u32(theme.foreground), to_u32);
            Some((rgb << 8) | 0xff)
        };
        let dim = Some((to_u32(theme.foreground) << 8) | 0xb0);
        let style = |color: Option<u32>| SpanStyle {
            color,
            ..SpanStyle::default()
        };
        let styles = vec![
            (TokenKind::Keyword, style(c(5))),
            (TokenKind::Function, style(c(4))),
            (TokenKind::Type, style(c(3))),
            (TokenKind::String, style(c(2))),
            (TokenKind::Escape, style(c(6))),
            (TokenKind::Constant, style(c(9))),
            (
                TokenKind::Comment,
                SpanStyle {
                    italic: true,
                    ..style(c(8))
                },
            ),
            (TokenKind::Property, style(c(6))),
            (TokenKind::Builtin, style(c(1))),
            (TokenKind::Attribute, style(c(11))),
            (TokenKind::Tag, style(c(1))),
            (TokenKind::Operator, style(dim)),
            (TokenKind::Punctuation, style(dim)),
            (
                TokenKind::Heading,
                SpanStyle {
                    bold: true,
                    ..style(c(4))
                },
            ),
        ];
        Self { styles }
    }

    /// A aparência de um tipo.
    #[must_use]
    pub fn style(&self, kind: TokenKind) -> SpanStyle {
        self.styles
            .iter()
            .find(|(k, _)| *k == kind)
            .map_or_else(SpanStyle::default, |(_, s)| *s)
    }
}

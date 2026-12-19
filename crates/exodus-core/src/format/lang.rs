//! Which formatter goes with which file. JSON uses our own reindenter
//! ([`super::json`]); the rest use the dprint ecosystem formatters
//! (owner, 2026-12-19: reuse well-tested formatters instead of writing
//! more code): `pretty_yaml`, `malva` (CSS, SCSS, Less) and `markup_fmt`
//! (HTML, XML). All of them keep comments.

use std::borrow::Cow;

use super::{ErrorKind, FormatError, Indent, json};

/// A language with a formatter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    /// JSON (also minifies).
    Json,
    /// YAML.
    Yaml,
    /// CSS.
    Css,
    /// SCSS.
    Scss,
    /// Less.
    Less,
    /// HTML.
    Html,
    /// XML (and SVG).
    Xml,
}

/// Extensions of each language.
const EXTENSIONS: [(Lang, &[&str]); 7] = [
    (Lang::Json, &["json"]),
    (Lang::Yaml, &["yaml", "yml"]),
    (Lang::Css, &["css"]),
    (Lang::Scss, &["scss"]),
    (Lang::Less, &["less"]),
    (Lang::Html, &["html", "htm"]),
    (Lang::Xml, &["xml", "svg", "xsd", "xsl", "plist"]),
];

impl Lang {
    /// The language of a file extension (`"yml"`), case ignored.
    #[must_use]
    pub fn of_extension(ext: &str) -> Option<Self> {
        let ext = ext.to_ascii_lowercase();
        EXTENSIONS
            .iter()
            .find(|(_, all)| all.contains(&ext.as_str()))
            .map(|(lang, _)| *lang)
    }

    /// Whether [`minify`] works for it.
    #[must_use]
    pub fn minifies(self) -> bool {
        self == Self::Json
    }
}

/// The text formatted, 2 spaces per level.
pub fn pretty(lang: Lang, text: &str) -> Result<String, FormatError> {
    match lang {
        Lang::Json => json::pretty(text, Indent::Spaces(2)),
        Lang::Yaml => yaml(text),
        Lang::Css => css(text, malva::Syntax::Css),
        Lang::Scss => css(text, malva::Syntax::Scss),
        Lang::Less => css(text, malva::Syntax::Less),
        Lang::Html => markup(text, markup_fmt::Language::Html),
        Lang::Xml => markup(text, markup_fmt::Language::Xml),
    }
}

/// The text compacted (JSON only: other languages come back as they are).
pub fn minify(lang: Lang, text: &str) -> Result<String, FormatError> {
    match lang {
        Lang::Json => json::minify(text),
        _ => Ok(text.to_owned()),
    }
}

/// A formatter's own message, at a byte offset.
fn syntax(text: &str, offset: usize, message: impl Into<String>) -> FormatError {
    FormatError::at(text, offset, ErrorKind::Syntax(message.into()))
}

fn yaml(text: &str) -> Result<String, FormatError> {
    let mut opts = pretty_yaml::config::FormatOptions::default();
    opts.layout.indent_width = 2;
    pretty_yaml::format_text(text, &opts).map_err(|e| syntax(text, e.offset(), e.message()))
}

fn css(text: &str, syntax_of: malva::Syntax) -> Result<String, FormatError> {
    let mut opts = malva::config::FormatOptions::default();
    opts.layout.indent_width = 2;
    malva::format_text(text, syntax_of, &opts).map_err(|e| match e {
        malva::Error::Parser(err, ..) => syntax(text, err.span.start, err.kind.to_string()),
    })
}

fn markup(text: &str, language: markup_fmt::Language) -> Result<String, FormatError> {
    let mut opts = markup_fmt::config::FormatOptions::default();
    opts.layout.indent_width = 2;
    // `<style>` goes through malva; scripts and the rest stay as written.
    markup_fmt::format_text(text, language, &opts, |code, hints| {
        Ok(embedded(code, &hints))
    })
    .map_err(|e| match e {
        markup_fmt::FormatError::Syntax(s) => syntax(text, s.pos, s.kind.to_string()),
        markup_fmt::FormatError::External(_) => syntax(text, 0, e.to_string()),
    })
}

/// A `<style>` block formatted with malva (left as is if it fails).
fn embedded<'a>(code: &'a str, hints: &markup_fmt::Hints) -> Cow<'a, str> {
    let syntax_of = match hints.ext {
        "css" => malva::Syntax::Css,
        "scss" => malva::Syntax::Scss,
        "less" => malva::Syntax::Less,
        _ => return Cow::Borrowed(code),
    };
    let mut opts = malva::config::FormatOptions::default();
    opts.layout.indent_width = 2;
    opts.layout.print_width = hints.print_width;
    malva::format_text(code, syntax_of, &opts).map_or(Cow::Borrowed(code), Cow::Owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escolhe_pela_extensao() {
        assert_eq!(Lang::of_extension("YML"), Some(Lang::Yaml));
        assert_eq!(Lang::of_extension("svg"), Some(Lang::Xml));
        assert_eq!(Lang::of_extension("rs"), None);
        assert!(Lang::Json.minifies() && !Lang::Css.minifies());
    }

    #[test]
    fn formata_cada_linguagem_mantendo_comentarios() {
        let y = pretty(Lang::Yaml, "a:   1\nl:\n    -   x  # c\n").unwrap();
        assert_eq!(y, "a: 1\nl:\n  - x # c\n");
        let c = pretty(Lang::Css, "a{color:red}/* c */").unwrap();
        assert_eq!(c, "a {\n  color: red;\n} /* c */\n");
        let x = pretty(Lang::Xml, "<r><!-- c --><i id=\"1\"/></r>").unwrap();
        assert_eq!(x, "<r>\n  <!-- c -->\n  <i id=\"1\" />\n</r>\n");
        let h = pretty(Lang::Html, "<div><style>a{color:red}</style></div>").unwrap();
        assert!(h.contains("color: red;"), "{h}");
    }

    #[test]
    fn erro_traz_linha_e_coluna() {
        let e = pretty(Lang::Css, "a {\n  color: red\n").unwrap_err();
        assert_eq!(e.line, 3);
        let e = pretty(Lang::Xml, "<r>\n  <a>\n</r>").unwrap_err();
        assert!(matches!(e.kind, ErrorKind::Syntax(_)));
        assert_eq!(minify(Lang::Css, "a {}").unwrap(), "a {}");
    }
}

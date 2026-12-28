//! Realce por linguagem: amostras pequenas, conferindo o tipo de token.

use super::grammar::{Registry, registry};
use super::highlighter::TreeSitter;
use super::kind::{SyntaxTheme, TokenKind};
use crate::editor::lang::Lang;
use crate::settings::themes::exodus_dark;
use crate::text_edit::model::TextModel;

use TokenKind as K;

/// O tipo do token que cobre a primeira ocorrência de `needle`.
fn kind_of(ts: &mut TreeSitter, m: &TextModel, needle: &str) -> Option<TokenKind> {
    let b = m.buffer();
    let at = b.text().find(needle)?;
    let line = b.line_of(at);
    let rel = at - b.line_start(line);
    let tokens = ts.tokens(b, line..line + 1);
    tokens[0]
        .iter()
        .find(|(r, _)| r.start <= rel && rel < r.end)
        .map(|(_, k)| *k)
}

fn check(lang: Lang, src: &str, cases: &[(&str, TokenKind)]) {
    let g = registry()
        .get(lang)
        .unwrap_or_else(|| panic!("{}", lang.name()));
    let mut ts = TreeSitter::new(g, SyntaxTheme::from_term(&exodus_dark())).unwrap();
    let m = TextModel::new(src);
    for (needle, want) in cases {
        assert_eq!(
            kind_of(&mut ts, &m, needle),
            Some(*want),
            "{}: {needle}",
            lang.name()
        );
    }
}

#[test]
fn rust_python_go() {
    check(
        Lang::Rust,
        "fn main() {\n    let s = \"oi\"; // nota\n    x.len();\n}\n",
        &[
            ("fn", K::Keyword),
            ("main", K::Function),
            ("\"oi\"", K::String),
            ("// nota", K::Comment),
            ("len", K::Function),
        ],
    );
    check(
        Lang::Python,
        "def f(x):\n    return 'a' # c\n",
        &[
            ("def", K::Keyword),
            ("f(", K::Function),
            ("'a'", K::String),
            ("# c", K::Comment),
        ],
    );
    check(
        Lang::Go,
        "package main\nfunc f() int { return 42 }\n",
        &[
            ("package", K::Keyword),
            ("f()", K::Function),
            ("int", K::Type),
            ("42", K::Constant),
        ],
    );
}

#[test]
fn js_ts_jsx_tsx() {
    check(
        Lang::JavaScript,
        "const a = 'x'; // c\nconst e = <div>oi</div>;\n",
        &[
            ("const", K::Keyword),
            ("'x'", K::String),
            ("// c", K::Comment),
            ("div", K::Tag),
        ],
    );
    check(
        Lang::TypeScript,
        "interface A { b: number }\nlet c: string = \"s\";\n",
        &[
            ("interface", K::Keyword),
            ("number", K::Type),
            ("\"s\"", K::String),
        ],
    );
    check(
        Lang::Tsx,
        "const e = <Foo bar=\"1\" />;\ntype T = string;\n",
        &[
            ("const", K::Keyword),
            ("\"1\"", K::String),
            ("string", K::Type),
        ],
    );
}

#[test]
fn php_java_c_cpp() {
    check(
        Lang::Php,
        "<?php\nfunction f() { return \"s\"; }\n",
        &[("function", K::Keyword), ("\"s\"", K::String)],
    );
    check(
        Lang::Java,
        "class A { int f() { return 1; } }\n",
        &[("class", K::Keyword), ("1", K::Constant)],
    );
    check(
        Lang::C,
        "#include <stdio.h>\nint main() { return 0; } /* c */\n",
        &[
            ("#include", K::Keyword),
            ("main", K::Function),
            ("/* c */", K::Comment),
        ],
    );
    check(
        Lang::Cpp,
        "namespace a { class B {}; }\nint x = 1; // c\n",
        &[("namespace", K::Keyword), ("// c", K::Comment)],
    );
}

#[test]
fn shell_e_dados() {
    check(
        Lang::Bash,
        "if [ -f x ]; then echo \"oi\"; fi # c\n",
        &[
            ("if", K::Keyword),
            ("\"oi\"", K::String),
            ("# c", K::Comment),
        ],
    );
    check(
        Lang::Json,
        "{\"a\": 1, \"b\": true}\n",
        &[("1", K::Constant), ("true", K::Constant)],
    );
    check(
        Lang::Yaml,
        "a: 1 # c\nb: \"s\"\n",
        &[("# c", K::Comment), ("\"s\"", K::String)],
    );
    check(
        Lang::Toml,
        "[pkg]\nname = \"x\" # c\nn = 3\n",
        &[
            ("\"x\"", K::String),
            ("# c", K::Comment),
            ("3", K::Constant),
        ],
    );
}

#[test]
fn web_e_outros() {
    check(
        Lang::Markdown,
        "# Titulo\n\ntexto\n",
        &[("Titulo", K::Heading)],
    );
    check(
        Lang::Html,
        "<div class=\"a\">oi</div><!-- c -->\n",
        &[
            ("div", K::Tag),
            ("class", K::Attribute),
            ("<!-- c -->", K::Comment),
        ],
    );
    check(
        Lang::Css,
        "a { color: red; } /* c */\n",
        &[("color", K::Property), ("/* c */", K::Comment)],
    );
    check(
        Lang::Sql,
        "SELECT a FROM t WHERE b = 'x'; -- c\n",
        &[
            ("SELECT", K::Keyword),
            ("'x'", K::String),
            ("-- c", K::Comment),
        ],
    );
    check(
        Lang::Dockerfile,
        "FROM alpine\n# c\nRUN echo oi\n",
        &[("FROM", K::Keyword), ("# c", K::Comment)],
    );
}

#[test]
fn config_lua_ruby_make() {
    check(
        Lang::Ini,
        "[Desktop Entry]\n# c\nName=Sinai\n",
        &[
            ("Desktop", K::Type),
            ("# c", K::Comment),
            ("Name", K::Property),
        ],
    );
    check(
        Lang::Lua,
        "local x = 'a' -- c\nfunction f() end\n",
        &[
            ("local", K::Keyword),
            ("'a'", K::String),
            ("-- c", K::Comment),
        ],
    );
    check(
        Lang::Ruby,
        "def f\n  puts 'a' # c\nend\n",
        &[("def", K::Keyword), ("'a'", K::String), ("# c", K::Comment)],
    );
    check(
        Lang::Make,
        "# c\nall: build\n\tcargo build\n",
        &[("# c", K::Comment)],
    );
}

/// Prova a preguiça do [`Registry`] (um registro novo não carrega nada
/// até pedirem uma linguagem), não a abertura do app: lá a gramática só
/// é pedida em `EditorTab::load_syntax`, numa tarefa de fundo, quando um
/// arquivo da linguagem abre.
#[test]
fn registro_novo_so_carrega_a_gramatica_pedida() {
    let reg = Registry::default();
    assert!(reg.loaded().is_empty(), "nada na abertura");
    assert!(reg.get(Lang::Toml).is_some());
    assert_eq!(reg.loaded(), [Lang::Toml]);
}

#[test]
fn realce_preparado_no_fundo_ja_vem_parseado() {
    let src = "fn a() {}\n";
    let m = TextModel::new(src);
    let mut ts = super::prepared(
        Lang::Rust,
        SyntaxTheme::from_term(&exodus_dark()),
        m.buffer(),
    )
    .unwrap();
    assert_eq!(ts.parses, 1);
    assert_eq!(kind_of(&mut ts, &m, "fn a"), Some(K::Keyword));
    assert_eq!(ts.parses, 1, "desenhar não reparseia");
    ts.invalidate();
    let _ = ts.tokens(m.buffer(), 0..1);
    assert_eq!(ts.parses, 2);
}

#[test]
fn realce_incremental_um_parse_por_mudanca() {
    let g = registry().get(Lang::Rust).unwrap();
    let mut ts = TreeSitter::new(g, SyntaxTheme::from_term(&exodus_dark())).unwrap();
    let src: String = (0..500).map(|i| format!("fn f{i}() {{}}\n")).collect();
    let mut m = TextModel::new(&src);
    m.take_changes();
    let _ = ts.tokens(m.buffer(), 0..40);
    let _ = ts.tokens(m.buffer(), 40..80);
    assert_eq!(ts.parses, 1, "rolar não reparseia");
    m.goto_line(10, 0);
    m.insert("// ");
    let changes = m.take_changes();
    crate::text_edit::highlight::Highlighter::edited(&mut ts, m.buffer(), &changes);
    assert_eq!(kind_of(&mut ts, &m, "// fn f10"), Some(K::Comment));
    assert_eq!(kind_of(&mut ts, &m, "fn f11"), Some(K::Keyword));
    assert_eq!(ts.parses, 2);
}

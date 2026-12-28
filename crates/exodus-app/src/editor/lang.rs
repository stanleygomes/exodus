//! Linguagem de um arquivo pelo nome (extensão ou nome fixo, como
//! `Dockerfile`), sem GPUI: ícone da aba (ids do `exodus_core::detect`),
//! como comentar, o que abre um nível de recuo e a gramática do
//! tree-sitter (que só é carregada quando um arquivo dela abre,
//! [`super::syntax`]).

use std::path::Path;

use crate::text_edit::ops::CommentStyle;

/// As linguagens com realce.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lang {
    /// Rust.
    Rust,
    /// Python.
    Python,
    /// JavaScript (com JSX).
    JavaScript,
    /// TypeScript.
    TypeScript,
    /// TSX.
    Tsx,
    /// Go.
    Go,
    /// PHP.
    Php,
    /// Java.
    Java,
    /// C.
    C,
    /// C++.
    Cpp,
    /// Bash e sh.
    Bash,
    /// JSON.
    Json,
    /// YAML.
    Yaml,
    /// TOML.
    Toml,
    /// Markdown.
    Markdown,
    /// HTML.
    Html,
    /// CSS.
    Css,
    /// SQL.
    Sql,
    /// Dockerfile.
    Dockerfile,
    /// INI, `.desktop`, `.conf` com seções.
    Ini,
    /// Lua.
    Lua,
    /// Ruby.
    Ruby,
    /// Makefile.
    Make,
}

/// Extensões (sem o ponto) de cada linguagem.
const EXTENSIONS: &[(Lang, &[&str])] = &[
    (Lang::Rust, &["rs"]),
    (Lang::Python, &["py", "pyi", "pyw"]),
    (Lang::JavaScript, &["js", "jsx", "mjs", "cjs"]),
    (Lang::TypeScript, &["ts", "mts", "cts"]),
    (Lang::Tsx, &["tsx"]),
    (Lang::Go, &["go"]),
    (Lang::Php, &["php", "phtml"]),
    (Lang::Java, &["java"]),
    (Lang::C, &["c", "h"]),
    (
        Lang::Cpp,
        &["cc", "cpp", "cxx", "hpp", "hh", "hxx", "c++", "h++"],
    ),
    (Lang::Bash, &["sh", "bash", "zsh"]),
    (Lang::Json, &["json", "jsonc"]),
    (Lang::Yaml, &["yaml", "yml"]),
    (Lang::Toml, &["toml"]),
    (Lang::Markdown, &["md", "markdown"]),
    (Lang::Html, &["html", "htm"]),
    (Lang::Css, &["css"]),
    (Lang::Sql, &["sql"]),
    (Lang::Dockerfile, &["dockerfile", "containerfile"]),
    (
        Lang::Ini,
        &[
            "ini",
            "desktop",
            "cfg",
            "conf",
            "service",
            "timer",
            "socket",
            "mount",
            "editorconfig",
            "gitconfig",
            "properties",
        ],
    ),
    (Lang::Lua, &["lua"]),
    (Lang::Ruby, &["rb", "rake", "gemspec", "ru"]),
    (Lang::Make, &["mk", "make"]),
    (Lang::Bash, &["env"]),
];

/// Nomes de arquivo sem extensão útil.
const NAMES: &[(&str, Lang)] = &[
    ("dockerfile", Lang::Dockerfile),
    ("containerfile", Lang::Dockerfile),
    (".bashrc", Lang::Bash),
    (".zshrc", Lang::Bash),
    (".profile", Lang::Bash),
    ("cargo.lock", Lang::Toml),
    ("makefile", Lang::Make),
    ("gnumakefile", Lang::Make),
    (".env", Lang::Bash),
    (".editorconfig", Lang::Ini),
    (".gitconfig", Lang::Ini),
    (".gitmodules", Lang::Ini),
    ("gemfile", Lang::Ruby),
    ("rakefile", Lang::Ruby),
];

impl Lang {
    /// Todas.
    pub const ALL: [Lang; 23] = [
        Lang::Rust,
        Lang::Python,
        Lang::JavaScript,
        Lang::TypeScript,
        Lang::Tsx,
        Lang::Go,
        Lang::Php,
        Lang::Java,
        Lang::C,
        Lang::Cpp,
        Lang::Bash,
        Lang::Json,
        Lang::Yaml,
        Lang::Toml,
        Lang::Markdown,
        Lang::Html,
        Lang::Css,
        Lang::Sql,
        Lang::Dockerfile,
        Lang::Ini,
        Lang::Lua,
        Lang::Ruby,
        Lang::Make,
    ];

    /// A linguagem do arquivo, pelo nome.
    #[must_use]
    pub fn of_path(path: &Path) -> Option<Lang> {
        let name = path.file_name()?.to_str()?.to_ascii_lowercase();
        if let Some((_, l)) = NAMES.iter().find(|(n, _)| *n == name) {
            return Some(*l);
        }
        if name.starts_with("dockerfile.") || name.ends_with(".dockerfile") {
            return Some(Lang::Dockerfile);
        }
        if name.starts_with(".env.") {
            return Some(Lang::Bash);
        }
        let ext = name.rsplit_once('.').map(|(_, e)| e)?;
        EXTENSIONS
            .iter()
            .find(|(_, exts)| exts.contains(&ext))
            .map(|(l, _)| *l)
    }

    /// Linguagem pela primeira linha (`#!/bin/bash`, `#!/usr/bin/env python3`).
    #[must_use]
    pub fn of_shebang(first_line: &str) -> Option<Lang> {
        let mut words = first_line.strip_prefix("#!")?.split_whitespace();
        let mut prog = words.next()?.rsplit('/').next()?;
        if prog == "env" {
            prog = words.find(|w| !w.starts_with('-'))?;
        }
        match prog {
            "sh" | "bash" | "zsh" | "dash" => Some(Lang::Bash),
            p if p.starts_with("python") => Some(Lang::Python),
            "node" | "deno" | "bun" => Some(Lang::JavaScript),
            "php" => Some(Lang::Php),
            "ruby" => Some(Lang::Ruby),
            "lua" => Some(Lang::Lua),
            _ => None,
        }
    }

    /// Nome curto (estado salvo, testes, log).
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Lang::Rust => "rust",
            Lang::Python => "python",
            Lang::JavaScript => "javascript",
            Lang::TypeScript => "typescript",
            Lang::Tsx => "tsx",
            Lang::Go => "go",
            Lang::Php => "php",
            Lang::Java => "java",
            Lang::C => "c",
            Lang::Cpp => "cpp",
            Lang::Bash => "bash",
            Lang::Json => "json",
            Lang::Yaml => "yaml",
            Lang::Toml => "toml",
            Lang::Markdown => "markdown",
            Lang::Html => "html",
            Lang::Css => "css",
            Lang::Sql => "sql",
            Lang::Dockerfile => "dockerfile",
            Lang::Ini => "ini",
            Lang::Lua => "lua",
            Lang::Ruby => "ruby",
            Lang::Make => "makefile",
        }
    }

    /// Ícone da aba (id do `exodus_core::detect`).
    #[must_use]
    pub const fn icon(self) -> &'static str {
        match self {
            Lang::Rust => "lang.rust",
            Lang::Python => "lang.python",
            Lang::JavaScript => "lang.javascript",
            Lang::TypeScript | Lang::Tsx => "lang.typescript",
            Lang::Go => "lang.go",
            Lang::Php => "lang.php",
            Lang::Java => "lang.java",
            Lang::C => "lang.c",
            Lang::Cpp => "lang.cpp",
            Lang::Bash => "lang.bash",
            Lang::Json => "file.json",
            Lang::Yaml => "file.yaml",
            Lang::Toml => "file.toml",
            Lang::Markdown => "file.markdown",
            Lang::Html => "file.html",
            Lang::Css => "file.css",
            Lang::Sql => "file.sql",
            Lang::Dockerfile => "tool.docker",
            Lang::Lua => "lang.lua",
            Lang::Ruby => "lang.ruby",
            Lang::Ini | Lang::Make => PLAIN_ICON,
        }
    }

    /// Como comentar uma linha.
    #[must_use]
    pub const fn comment(self) -> Option<CommentStyle> {
        Some(match self {
            Lang::Python
            | Lang::Bash
            | Lang::Yaml
            | Lang::Toml
            | Lang::Dockerfile
            | Lang::Ini
            | Lang::Ruby
            | Lang::Make => CommentStyle::Line("#"),
            Lang::Lua => CommentStyle::Line("--"),
            Lang::Sql => CommentStyle::Line("--"),
            Lang::Html | Lang::Markdown => CommentStyle::Block("<!--", "-->"),
            Lang::Css => CommentStyle::Block("/*", "*/"),
            Lang::Json => return None,
            _ => CommentStyle::Line("//"),
        })
    }

    /// Depois destes, o Enter recua um nível a mais.
    #[must_use]
    pub const fn openers(self) -> &'static str {
        match self {
            Lang::Python => ":([{",
            Lang::Yaml => ":[{",
            Lang::Markdown | Lang::Dockerfile | Lang::Ini | Lang::Make => "",
            Lang::Ruby | Lang::Lua => "([{",
            _ => "{([",
        }
    }
}

/// Ícone de arquivo sem linguagem conhecida.
pub const PLAIN_ICON: &str = "file.text";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linguagem_pelo_nome() {
        let of = |p: &str| Lang::of_path(Path::new(p));
        assert_eq!(of("/x/src/main.rs"), Some(Lang::Rust));
        assert_eq!(of("App.TSX"), Some(Lang::Tsx));
        assert_eq!(of("Dockerfile"), Some(Lang::Dockerfile));
        assert_eq!(of("Dockerfile.prod"), Some(Lang::Dockerfile));
        assert_eq!(of("a/Cargo.lock"), Some(Lang::Toml));
        assert_eq!(of("notas.txt"), None);
        assert_eq!(of("Makefile"), Some(Lang::Make));
        assert_eq!(of("dev.app.desktop"), Some(Lang::Ini));
        assert_eq!(of(".env.local"), Some(Lang::Bash));
        assert_eq!(of("Gemfile"), Some(Lang::Ruby));
        assert_eq!(
            Lang::of_shebang("#!/usr/bin/env python3"),
            Some(Lang::Python)
        );
        assert_eq!(Lang::of_shebang("#!/bin/bash -e"), Some(Lang::Bash));
    }

    #[test]
    fn todo_icone_existe_no_core() {
        for l in Lang::ALL {
            assert!(
                exodus_core::detect::color_of(l.icon()).is_some(),
                "{}",
                l.icon()
            );
        }
        assert!(exodus_core::detect::color_of(PLAIN_ICON).is_some());
    }
}

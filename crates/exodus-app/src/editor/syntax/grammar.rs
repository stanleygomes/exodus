//! Gramáticas do tree-sitter, **carregadas sob demanda**: nada é criado
//! na abertura do app; a gramática de uma linguagem (a `Language` e a
//! consulta de realce compilada, que é a parte cara) nasce no primeiro
//! arquivo dela e fica para os próximos.

use std::sync::OnceLock;

use tree_sitter::{Language, Query};

use super::kind::TokenKind;
use crate::editor::lang::Lang;

/// Uma gramática pronta: a linguagem, a consulta e o tipo de token de
/// cada captura.
pub struct Grammar {
    /// A linguagem do tree-sitter.
    pub language: Language,
    /// A consulta de realce.
    pub query: Query,
    /// Tipo de token por índice de captura (`None` = sem cor).
    pub kinds: Vec<Option<TokenKind>>,
}

/// As gramáticas já carregadas (uma vaga por linguagem).
pub struct Registry {
    slots: [OnceLock<Option<Grammar>>; Lang::ALL.len()],
}

impl Default for Registry {
    fn default() -> Self {
        Self {
            slots: std::array::from_fn(|_| OnceLock::new()),
        }
    }
}

impl Registry {
    /// A gramática de `lang`, carregada agora se for a primeira vez.
    /// `None` se a consulta não compilou (fica sem realce, no log).
    pub fn get(&self, lang: Lang) -> Option<&Grammar> {
        let slot = self.slots.get(index(lang))?;
        slot.get_or_init(|| build(lang)).as_ref()
    }

    /// As linguagens já carregadas.
    #[must_use]
    pub fn loaded(&self) -> Vec<Lang> {
        Lang::ALL
            .into_iter()
            .filter(|l| self.slots[index(*l)].get().is_some())
            .collect()
    }
}

/// O registro do app.
pub fn registry() -> &'static Registry {
    static REG: OnceLock<Registry> = OnceLock::new();
    REG.get_or_init(Registry::default)
}

fn index(lang: Lang) -> usize {
    Lang::ALL.iter().position(|l| *l == lang).unwrap_or(0)
}

/// A linguagem e as consultas (a herdada antes, a própria por último: no
/// realce, a captura do padrão mais novo vence no mesmo nó).
fn source(lang: Lang) -> (Language, Vec<&'static str>) {
    use tree_sitter_javascript as js;
    match lang {
        Lang::Rust => (
            tree_sitter_rust::LANGUAGE.into(),
            vec![tree_sitter_rust::HIGHLIGHTS_QUERY],
        ),
        Lang::Python => (
            tree_sitter_python::LANGUAGE.into(),
            vec![tree_sitter_python::HIGHLIGHTS_QUERY],
        ),
        Lang::JavaScript => (
            js::LANGUAGE.into(),
            vec![js::HIGHLIGHT_QUERY, js::JSX_HIGHLIGHT_QUERY],
        ),
        Lang::TypeScript => (
            tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            vec![
                js::HIGHLIGHT_QUERY,
                tree_sitter_typescript::HIGHLIGHTS_QUERY,
            ],
        ),
        Lang::Tsx => (
            tree_sitter_typescript::LANGUAGE_TSX.into(),
            vec![
                js::HIGHLIGHT_QUERY,
                js::JSX_HIGHLIGHT_QUERY,
                tree_sitter_typescript::HIGHLIGHTS_QUERY,
            ],
        ),
        Lang::Go => (
            tree_sitter_go::LANGUAGE.into(),
            vec![tree_sitter_go::HIGHLIGHTS_QUERY],
        ),
        Lang::Php => (
            tree_sitter_php::LANGUAGE_PHP.into(),
            vec![tree_sitter_php::HIGHLIGHTS_QUERY],
        ),
        Lang::Java => (
            tree_sitter_java::LANGUAGE.into(),
            vec![tree_sitter_java::HIGHLIGHTS_QUERY],
        ),
        Lang::C => (
            tree_sitter_c::LANGUAGE.into(),
            vec![tree_sitter_c::HIGHLIGHT_QUERY],
        ),
        Lang::Cpp => (
            tree_sitter_cpp::LANGUAGE.into(),
            vec![
                tree_sitter_c::HIGHLIGHT_QUERY,
                tree_sitter_cpp::HIGHLIGHT_QUERY,
            ],
        ),
        other => data_source(other),
    }
}

/// Shell, dados, web e o resto.
fn data_source(lang: Lang) -> (Language, Vec<&'static str>) {
    match lang {
        Lang::Bash => (
            tree_sitter_bash::LANGUAGE.into(),
            vec![tree_sitter_bash::HIGHLIGHT_QUERY],
        ),
        Lang::Json => (
            tree_sitter_json::LANGUAGE.into(),
            vec![tree_sitter_json::HIGHLIGHTS_QUERY],
        ),
        Lang::Yaml => (
            tree_sitter_yaml::LANGUAGE.into(),
            vec![tree_sitter_yaml::HIGHLIGHTS_QUERY],
        ),
        Lang::Toml => (
            tree_sitter_toml_ng::LANGUAGE.into(),
            vec![tree_sitter_toml_ng::HIGHLIGHTS_QUERY],
        ),
        Lang::Markdown => (
            tree_sitter_md::LANGUAGE.into(),
            vec![tree_sitter_md::HIGHLIGHT_QUERY_BLOCK],
        ),
        Lang::Html => (
            tree_sitter_html::LANGUAGE.into(),
            vec![tree_sitter_html::HIGHLIGHTS_QUERY],
        ),
        Lang::Css => (
            tree_sitter_css::LANGUAGE.into(),
            vec![tree_sitter_css::HIGHLIGHTS_QUERY],
        ),
        Lang::Sql => (
            tree_sitter_sequel::LANGUAGE.into(),
            vec![tree_sitter_sequel::HIGHLIGHTS_QUERY],
        ),
        Lang::Dockerfile => (
            tree_sitter_containerfile::LANGUAGE.into(),
            vec![tree_sitter_containerfile::HIGHLIGHTS_QUERY],
        ),
        other => more_source(other),
    }
}

/// As que vieram depois (config, Lua, Ruby, Make).
fn more_source(lang: Lang) -> (Language, Vec<&'static str>) {
    match lang {
        Lang::Ini => (
            tree_sitter_ini::LANGUAGE.into(),
            vec![tree_sitter_ini::HIGHLIGHTS_QUERY],
        ),
        Lang::Lua => (
            tree_sitter_lua::LANGUAGE.into(),
            vec![tree_sitter_lua::HIGHLIGHTS_QUERY],
        ),
        Lang::Ruby => (
            tree_sitter_ruby::LANGUAGE.into(),
            vec![tree_sitter_ruby::HIGHLIGHTS_QUERY],
        ),
        Lang::Make => (
            tree_sitter_make::LANGUAGE.into(),
            vec![tree_sitter_make::HIGHLIGHTS_QUERY],
        ),
        _ => (
            tree_sitter_json::LANGUAGE.into(),
            vec![tree_sitter_json::HIGHLIGHTS_QUERY],
        ),
    }
}

fn compile(lang: Lang, language: &Language, queries: &[&str]) -> Option<Query> {
    let query = Query::new(language, &queries.concat()).or_else(|e| {
        tracing::debug!(lang = lang.name(), error = %e, "consulta herdada não serve");
        Query::new(language, queries.last().copied().unwrap_or_default())
    });
    query
        .inspect_err(|e| tracing::warn!(lang = lang.name(), error = %e, "realce sem consulta"))
        .ok()
}

/// Compila as consultas juntas; se a herdada não servir nesta gramática,
/// fica só a própria.
fn build(lang: Lang) -> Option<Grammar> {
    let started = std::time::Instant::now();
    let (language, queries) = source(lang);
    let query = compile(lang, &language, &queries)?;
    let kinds = query
        .capture_names()
        .iter()
        .map(|n| TokenKind::of_capture(n))
        .collect();
    tracing::debug!(
        lang = lang.name(),
        us = started.elapsed().as_micros(),
        "gramática carregada"
    );
    Some(Grammar {
        language,
        query,
        kinds,
    })
}

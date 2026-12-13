//! Catálogos de textos (`locales/*.toml`) e textos da interface:
//! - os catálogos têm as mesmas chaves e nenhuma fica vazia;
//! - toda chave é usada no código (nada órfão);
//! - nenhum texto de interface fica literal fora do catálogo (exceção
//!   marcada com `// no-i18n:` na linha ou na linha de cima).

// Crate só de teste: falhar com panic é o comportamento esperado aqui.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use toml_edit::{DocumentMut, Item, Table};

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Chaves de um catálogo; tabela de plural (`one`/`other`) vira uma chave.
fn catalog_keys(path: &Path) -> BTreeSet<String> {
    let doc: DocumentMut = std::fs::read_to_string(path).unwrap().parse().unwrap();
    let mut out = BTreeSet::new();
    flatten(doc.as_table(), "", &mut out, path);
    out
}

fn flatten(table: &Table, prefix: &str, out: &mut BTreeSet<String>, path: &Path) {
    for (name, item) in table {
        let key = if prefix.is_empty() {
            name.to_owned()
        } else {
            format!("{prefix}.{name}")
        };
        match item {
            Item::Value(v) => {
                let text = v.as_str().unwrap_or_default();
                assert!(!text.trim().is_empty(), "{}: {key} vazia", path.display());
                out.insert(key);
            }
            Item::Table(t) if is_plural(t) => {
                out.insert(key);
            }
            Item::Table(t) => flatten(t, &key, out, path),
            _ => panic!("{key}: esperava texto ou tabela"),
        }
    }
}

/// Tabela só com formas de plural (`zero`, `one`, `other`).
fn is_plural(t: &Table) -> bool {
    t.contains_key("one")
        && t.contains_key("other")
        && t.iter().all(|(k, _)| matches!(k, "zero" | "one" | "other"))
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn sources() -> Vec<(String, String)> {
    let src = crate_dir().join("src");
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    files.sort();
    files
        .into_iter()
        .map(|f| {
            let rel = f.strip_prefix(&src).unwrap().to_string_lossy().into_owned();
            (rel, std::fs::read_to_string(&f).unwrap())
        })
        .collect()
}

#[test]
fn catalogos_tem_as_mesmas_chaves() {
    let dir = crate_dir().join("locales");
    let en = catalog_keys(&dir.join("en.toml"));
    let pt = catalog_keys(&dir.join("pt-BR.toml"));
    let missing: Vec<&String> = en.difference(&pt).collect();
    let extra: Vec<&String> = pt.difference(&en).collect();
    assert!(missing.is_empty(), "faltam no pt-BR: {missing:?}");
    assert!(extra.is_empty(), "sobram no pt-BR: {extra:?}");
    let compiled: BTreeSet<String> = exodus_app::i18n::keys()
        .iter()
        .map(|k| (*k).to_owned())
        .collect();
    assert_eq!(compiled, en, "o binário tem outro catálogo");
}

/// Chaves citadas no código: `t!("…"`, `tp!("…"` e `key("…")`
/// (o literal pode vir na linha de baixo).
fn used_keys() -> BTreeSet<String> {
    let mut used = BTreeSet::new();
    for (_, text) in sources() {
        for marker in ["t!(", "tp!(", "key("] {
            for (i, _) in text.match_indices(marker) {
                let rest = text[i + marker.len()..].trim_start();
                let Some(rest) = rest.strip_prefix('"') else {
                    continue;
                };
                if let Some(end) = rest.find('"') {
                    used.insert(rest[..end].to_owned());
                }
            }
        }
    }
    used
}

#[test]
fn nenhuma_chave_orfa() {
    let used = used_keys();
    let orphans: Vec<&&str> = exodus_app::i18n::keys()
        .iter()
        .filter(|k| !used.contains(**k))
        .collect();
    assert!(orphans.is_empty(), "chaves sem uso: {orphans:?}");
}

/// Parece texto para gente ler: acento, duas palavras ou `Palavra`.
fn looks_human(s: &str) -> bool {
    let accented = s
        .chars()
        .any(|c| matches!(c, 'À'..='ÿ') && c.is_alphabetic());
    let words: Vec<&str> = s.split(' ').collect();
    let two_words = words.windows(2).any(|w| {
        let alpha = |p: &str| p.chars().filter(|c| c.is_alphabetic()).count() >= 2;
        alpha(w[0]) && alpha(w[1])
    });
    let mut chars = s.chars();
    let capitalized = s.len() >= 3
        && chars.next().is_some_and(char::is_uppercase)
        && chars.all(char::is_lowercase);
    accented || two_words || capitalized
}

/// Literais de uma linha (sem o conteúdo de escapes).
fn literals(line: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut it = line.char_indices();
    while let Some((start, c)) = it.next() {
        if c != '"' || line[..start].ends_with('\'') {
            continue;
        }
        let mut text = String::new();
        let mut escaped = false;
        for (_, c) in it.by_ref() {
            match (escaped, c) {
                (false, '\\') => escaped = true,
                (false, '"') => break,
                _ => {
                    escaped = false;
                    text.push(c);
                }
            }
        }
        out.push((start, text));
    }
    out
}

/// Arquivo fora da regra: testes, o próprio catálogo e medições internas.
fn exempt(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    rel.starts_with("i18n/")
        || rel.starts_with("bench/")
        || rel.contains("tests/")
        || matches!(name, "probe.rs" | "trace.rs")
        || name.starts_with("tests")
        || name.ends_with("_tests.rs")
}

const LOGS: [&str; 10] = [
    "tracing::",
    "debug!(",
    "info!(",
    "warn!(",
    "error!(",
    "trace!(",
    "panic!(",
    "assert",
    "expect(",
    "unreachable!(",
];
const PROTOCOL: [&str; 3] = [".key_context(", "call_method", "receive_signal"];

/// Linhas com texto de interface literal num arquivo.
fn literal_ui_text(rel: &str, text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let (mut depth, mut skip) = (0_i32, 0_i32);
    let mut out = Vec::new();
    let balance = |l: &str, open: &[char], close: &[char]| {
        let n = |set: &[char]| l.chars().filter(|c| set.contains(c)).count() as i32;
        n(open) - n(close)
    };
    for (i, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with("#[cfg(test)]") {
            break;
        }
        if trimmed.starts_with("//") {
            continue;
        }
        if skip > 0 {
            skip = (skip + balance(line, &['[', '{'], &[']', '}'])).max(0);
            continue;
        }
        if depth > 0 {
            depth = (depth + balance(line, &['('], &[')'])).max(0);
            continue;
        }
        if let Some(at) = LOGS.iter().filter_map(|m| line.find(m)).min() {
            depth = balance(&line[at..], &['('], &[')']).max(0);
            continue;
        }
        if line.contains("no-i18n") || PROTOCOL.iter().any(|p| line.contains(p)) {
            continue;
        }
        if i > 0 && lines[i - 1].trim().starts_with("// no-i18n:") {
            skip = balance(line, &['[', '{'], &[']', '}']).max(0);
            continue;
        }
        let human = literals(line).into_iter().any(|(at, s)| {
            let before = line[..at].trim_end();
            let catalog = before.ends_with("t!(") || before.ends_with("tp!(");
            !catalog && !before.ends_with("key(") && looks_human(&s)
        });
        if human {
            out.push(format!("{rel}:{}: {trimmed}", i + 1));
        }
    }
    out
}

#[test]
fn nenhum_texto_de_interface_fora_do_catalogo() {
    let found: Vec<String> = sources()
        .iter()
        .filter(|(rel, _)| !exempt(rel))
        .flat_map(|(rel, text)| literal_ui_text(rel, text))
        .collect();
    assert!(
        found.is_empty(),
        "texto literal na interface (use t!/tp! ou marque `// no-i18n:`):\n{}",
        found.join("\n")
    );
}

#[test]
fn o_detector_acha_texto_literal() {
    let sample = "fn f() {\n    div().child(\"Nova aba\");\n    dim(\"ação\");\n    \
                  tracing::warn!(\"não conta\");\n    t!(\"a.b\");\n    \
                  x(\"Ok\"); // no-i18n: sigla\n}\n";
    let found = literal_ui_text("x.rs", sample);
    assert_eq!(found.len(), 2, "{found:?}");
}

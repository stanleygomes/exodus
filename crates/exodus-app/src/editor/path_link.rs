//! Caminhos de arquivo numa linha do terminal (Ctrl+clique), sem GPUI:
//! `arq`, `arq:linha`, `arq:linha:col` nos formatos de rustc/cargo
//! (`--> src/a.rs:3:5`), pytest e traceback do Python
//! (`File "a.py", line 3`), node (`at f (/a.js:3:5)`, `file:///`), tsc
//! (`a.ts(3,5)`), go (`./a.go:3:5`, `a.go:3 +0x1d`), gcc (`a.c:3:5:`) e o
//! Claude Code (`Update(src/a.rs)`, `src/a.rs:3`).
//!
//! As colunas são índices na linha de caracteres da tela (uma célula por
//! caractere). Quem chama resolve contra a pasta da aba ([`resolve`]) e,
//! no host local, confere se existe.

use std::ops::Range;
use std::path::{Path, PathBuf};

/// Um caminho achado na linha.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathHit {
    /// Colunas do texto clicável (sublinhado no hover).
    pub cols: Range<usize>,
    /// O caminho como escrito (sem `file://` nem o `:linha`).
    pub path: String,
    /// Linha (1 = a primeira).
    pub line: Option<u32>,
    /// Coluna (1 = a primeira).
    pub col: Option<u32>,
}

/// Separam um caminho do resto.
const DELIMITERS: &str = "\"'`()[]{}<>,;|│⎿⏺●";

fn is_delim(c: char) -> bool {
    c.is_whitespace() || c.is_control() || DELIMITERS.contains(c) || c == '\u{FDD0}'
}

/// O caminho sob a coluna `col`, se houver.
#[must_use]
pub fn find_at(row: &[char], col: usize) -> Option<PathHit> {
    find_all(row).into_iter().find(|h| h.cols.contains(&col))
}

/// Todos os caminhos da linha, em ordem.
#[must_use]
pub fn find_all(row: &[char]) -> Vec<PathHit> {
    let mut hits = python_frames(row);
    for hit in tokens(row) {
        if !hits.iter().any(|h| overlaps(&h.cols, &hit.cols)) {
            hits.push(hit);
        }
    }
    hits.sort_by_key(|h| h.cols.start);
    hits
}

fn overlaps(a: &Range<usize>, b: &Range<usize>) -> bool {
    a.start < b.end && b.start < a.end
}

/// `File "/a/b.py", line 12, in f` (traceback do Python).
fn python_frames(row: &[char]) -> Vec<PathHit> {
    let text: String = row.iter().collect();
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = text[from..].find("File \"").map(|i| from + i) {
        let start = i + "File \"".len();
        let Some(len) = text[start..].find('"') else {
            break;
        };
        let end = start + len;
        let line = text[end..]
            .strip_prefix("\", line ")
            .and_then(|r| r.split(|c: char| !c.is_ascii_digit()).next())
            .and_then(|n| n.parse().ok());
        from = end;
        if !looks_like_path(&text[start..end]) {
            continue;
        }
        let (a, b) = (char_col(&text, start), char_col(&text, end));
        out.push(PathHit {
            cols: a..b,
            path: text[start..end].to_owned(),
            line,
            col: None,
        });
    }
    out
}

fn char_col(text: &str, byte: usize) -> usize {
    text[..byte].chars().count()
}

/// Trechos sem separador que parecem caminho.
fn tokens(row: &[char]) -> Vec<PathHit> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < row.len() {
        if is_delim(row[i]) {
            i += 1;
            continue;
        }
        let start = i;
        while i < row.len() && !is_delim(row[i]) {
            i += 1;
        }
        let word: String = row[start..i].iter().collect();
        let paren = tsc_position(&row[i..]);
        if let Some(mut hit) = parse_token(&word, start) {
            if hit.line.is_none()
                && let Some((line, col, len)) = paren
            {
                (hit.line, hit.col) = (Some(line), Some(col));
                hit.cols.end = i + len;
            }
            out.push(hit);
        }
    }
    out
}

/// `(12,5)` logo depois do caminho (tsc): linha, coluna e tamanho.
fn tsc_position(rest: &[char]) -> Option<(u32, u32, usize)> {
    let text: String = rest.iter().take(24).collect();
    let inner = text.strip_prefix('(')?;
    let close = inner.find(')')?;
    let (l, c) = inner[..close].split_once(',')?;
    Some((l.trim().parse().ok()?, c.trim().parse().ok()?, close + 2))
}

/// Um trecho: tira `file://`, o `:linha:col` do fim e a pontuação; vale
/// se parecer caminho.
fn parse_token(word: &str, start: usize) -> Option<PathHit> {
    let lead = word.len() - word.trim_start_matches("file://").len();
    let body = &word[lead..];
    let trimmed = body.trim_end_matches(['.', ':', ',', '!', '?']);
    let mut parts = trimmed.split(':');
    let path = parts.next()?;
    let nums: Vec<u32> = parts.map_while(|p| p.parse().ok()).collect();
    if !looks_like_path(path) {
        return None;
    }
    let used = path.len() + nums.iter().map(|n| n.to_string().len() + 1).sum::<usize>();
    let len = word[..lead + used.min(body.len())].chars().count();
    Some(PathHit {
        cols: start..start + len,
        path: path.to_owned(),
        line: nums.first().copied(),
        col: nums.get(1).copied(),
    })
}

/// Tem cara de caminho: com `/`, ou `nome.ext` com letra no nome e
/// extensão curta; nunca URL nem número.
fn looks_like_path(path: &str) -> bool {
    if path.is_empty() || path.contains("://") || path.starts_with(['-', '+']) {
        return false;
    }
    let name = path.rsplit('/').next().unwrap_or(path);
    let has_letter = path.chars().any(char::is_alphabetic);
    if path.contains('/') {
        return has_letter && path != "/" && !path.ends_with("//");
    }
    let Some((stem, ext)) = name.rsplit_once('.') else {
        return false;
    };
    // Extensão de uma letra só as conhecidas (`a.c`, sim; `e.g`, não).
    let short_ok = ext.len() > 1 || "chmrsdv".contains(ext);
    has_letter
        && !stem.is_empty()
        && short_ok
        && (1..=10).contains(&ext.len())
        && ext.chars().all(|c| c.is_ascii_alphanumeric())
        && ext.chars().any(|c| c.is_ascii_alphabetic())
}

/// O caminho absoluto: `~` é a home; relativo, contra a pasta da aba.
/// `None` se não der absoluto (aba sem pasta conhecida): um relativo
/// como `-c:!cmd` viraria opção do `$EDITOR`.
#[must_use]
pub fn resolve(raw: &str, cwd: Option<&str>, home: Option<&str>) -> Option<PathBuf> {
    let path = if let Some(rest) = raw.strip_prefix("~/")
        && let Some(home) = home
    {
        normalize(&Path::new(home).join(rest))
    } else {
        let p = Path::new(raw);
        match cwd {
            Some(dir) if p.is_relative() => normalize(&Path::new(dir).join(p)),
            _ => normalize(p),
        }
    };
    path.is_absolute().then_some(path)
}

/// Tira `.` e `..` sem ir ao disco.
fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
#[path = "path_link_tests.rs"]
mod tests;

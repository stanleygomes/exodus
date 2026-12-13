//! Realce das palavras alteradas: em cada trecho, a sequência de linhas
//! removidas seguida de adicionadas é pareada uma a uma, e o que difere
//! entre o começo e o fim comuns (cortado em fronteira de palavra) vira
//! o destaque. Simples, barato e acerta o caso comum (uma palavra
//! trocada numa linha). Sem GPUI.

use std::collections::HashMap;
use std::ops::Range;

use exodus_core::git::{Hunk, LineKind};

/// Destaques por `(trecho, linha)`, em bytes do texto da linha.
pub type Emphasis = HashMap<(usize, usize), Range<usize>>;

/// Os destaques de todos os trechos.
#[must_use]
pub fn emphasis(hunks: &[Hunk]) -> Emphasis {
    let mut out = Emphasis::new();
    for (h, hunk) in hunks.iter().enumerate() {
        let mut i = 0;
        while i < hunk.lines.len() {
            let removed: Vec<usize> = run(hunk, i, LineKind::Removed);
            let added: Vec<usize> = run(hunk, i + removed.len(), LineKind::Added);
            if removed.is_empty() {
                i += added.len().max(1);
                continue;
            }
            for (&r, &a) in removed.iter().zip(&added) {
                let (old, new) = (&hunk.lines[r].text, &hunk.lines[a].text);
                if let Some((ro, an)) = changed(old, new) {
                    out.insert((h, r), ro);
                    out.insert((h, a), an);
                }
            }
            i += removed.len() + added.len();
        }
    }
    out
}

fn run(hunk: &Hunk, from: usize, kind: LineKind) -> Vec<usize> {
    (from..hunk.lines.len())
        .take_while(|&i| hunk.lines[i].kind == kind)
        .collect()
}

/// As faixas que diferem em `old` e `new`; `None` se nada em comum
/// (linha reescrita: destacar tudo só polui).
#[must_use]
pub fn changed(old: &str, new: &str) -> Option<(Range<usize>, Range<usize>)> {
    let prefix = common_prefix(old, new);
    let max_suffix = old.len().min(new.len()) - prefix;
    let suffix = common_suffix(&old[prefix..], &new[prefix..]).min(max_suffix);
    if prefix + suffix == 0 {
        return None;
    }
    let ro = prefix..old.len() - suffix;
    let an = prefix..new.len() - suffix;
    (!(ro.is_empty() && an.is_empty())).then_some((ro, an))
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Bytes iguais no começo, recuando até a fronteira de palavra.
fn common_prefix(a: &str, b: &str) -> usize {
    let mut end = 0;
    for ((i, ca), cb) in a.char_indices().zip(b.chars()) {
        if ca != cb {
            break;
        }
        end = i + ca.len_utf8();
    }
    let last_free = a[..end].chars().next_back().is_none_or(|c| !is_word(c));
    let next_free = |s: &str| s[end..].chars().next().is_none_or(|c| !is_word(c));
    if last_free || (next_free(a) && next_free(b)) {
        return end;
    }
    a[..end]
        .char_indices()
        .rev()
        .find(|&(_, c)| !is_word(c))
        .map_or(0, |(i, c)| i + c.len_utf8())
}

/// Bytes iguais no fim, avançando até a fronteira de palavra.
fn common_suffix(a: &str, b: &str) -> usize {
    let mut len = 0;
    for (ca, cb) in a.chars().rev().zip(b.chars().rev()) {
        if ca != cb {
            break;
        }
        len += ca.len_utf8();
    }
    let start_a = a.len() - len;
    let start_b = b.len() - len;
    let first_free = a[start_a..].chars().next().is_none_or(|c| !is_word(c));
    let prev_free =
        |s: &str, start: usize| s[..start].chars().next_back().is_none_or(|c| !is_word(c));
    if first_free || (prev_free(a, start_a) && prev_free(b, start_b)) {
        return len;
    }
    a[start_a..]
        .char_indices()
        .find(|&(_, c)| !is_word(c))
        .map_or(0, |(i, _)| len - i)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palavra_trocada_no_meio() {
        let (o, n) = changed("let x = old_value;", "let x = new_value;").unwrap();
        assert_eq!(&"let x = old_value;"[o], "old_value");
        assert_eq!(&"let x = new_value;"[n], "new_value");
    }

    #[test]
    fn insercao_e_linha_reescrita() {
        let (o, n) = changed("f(a)", "f(a, b)").unwrap();
        assert_eq!(&"f(a)"[o], "");
        assert_eq!(&"f(a, b)"[n], ", b");
        assert_eq!(changed("abc", "xyz"), None);
        let (o, n) = changed("ação boa", "ação ruim").unwrap();
        assert_eq!((&"ação boa"[o], &"ação ruim"[n]), ("boa", "ruim"));
    }
}

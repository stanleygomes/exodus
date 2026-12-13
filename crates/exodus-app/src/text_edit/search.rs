//! Buscar no texto (Ctrl+F/H, Ctrl+D), sem GPUI. Texto literal; sem
//! maiúsculas exatas compara só letras ASCII sem caixa (as posições em
//! bytes continuam valendo, porque a troca de caixa ASCII não muda o
//! tamanho).

use std::ops::Range;

use super::buffer::Buffer;

/// Ocorrências guardadas no máximo (arquivo enorme não trava a busca).
pub const MAX_MATCHES: usize = 100_000;

fn haystack(buffer: &Buffer, case_sensitive: bool) -> String {
    let text = buffer.text();
    if case_sensitive {
        text
    } else {
        text.to_ascii_lowercase()
    }
}

fn needle(query: &str, case_sensitive: bool) -> String {
    if case_sensitive {
        query.to_owned()
    } else {
        query.to_ascii_lowercase()
    }
}

/// Todas as ocorrências de `query`, em ordem (até [`MAX_MATCHES`]).
#[must_use]
pub fn find_all(buffer: &Buffer, query: &str, case_sensitive: bool) -> Vec<Range<usize>> {
    if query.is_empty() {
        return Vec::new();
    }
    let (hay, q) = (
        haystack(buffer, case_sensitive),
        needle(query, case_sensitive),
    );
    hay.match_indices(&q)
        .take(MAX_MATCHES)
        .map(|(i, m)| i..i + m.len())
        .collect()
}

/// A primeira ocorrência que começa em `from` ou depois.
#[must_use]
pub fn next_from(
    buffer: &Buffer,
    query: &str,
    case_sensitive: bool,
    from: usize,
) -> Option<Range<usize>> {
    if query.is_empty() {
        return None;
    }
    let (hay, q) = (
        haystack(buffer, case_sensitive),
        needle(query, case_sensitive),
    );
    let from = from.min(hay.len());
    let start = (from..=hay.len()).find(|i| hay.is_char_boundary(*i))?;
    hay[start..]
        .find(&q)
        .map(|i| start + i..start + i + q.len())
}

/// Índice da ocorrência atual: a primeira que começa em `at` ou depois
/// (dando a volta).
#[must_use]
pub fn nearest(matches: &[Range<usize>], at: usize) -> Option<usize> {
    if matches.is_empty() {
        return None;
    }
    Some(matches.partition_point(|m| m.start < at) % matches.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acha_com_e_sem_caixa() {
        let b = Buffer::new("Foo foo FOO é foo");
        assert_eq!(find_all(&b, "foo", true), [4..7, 15..18]);
        assert_eq!(find_all(&b, "foo", false).len(), 4);
        assert_eq!(next_from(&b, "foo", true, 5), Some(15..18));
        assert_eq!(next_from(&b, "foo", true, 16), None);
        assert!(find_all(&b, "", true).is_empty());
    }

    #[test]
    fn mais_proxima_da_a_volta() {
        let m = [1..2, 5..6, 9..10];
        assert_eq!(nearest(&m, 0), Some(0));
        assert_eq!(nearest(&m, 5), Some(1));
        assert_eq!(nearest(&m, 10), Some(0));
        assert_eq!(nearest(&[], 3), None);
    }
}

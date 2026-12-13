//! Buscar no texto (Ctrl+F/H, Ctrl+D), sem GPUI. Texto literal; sem
//! maiúsculas exatas compara só letras ASCII sem caixa (as posições em
//! bytes continuam valendo, porque a troca de caixa ASCII não muda o
//! tamanho). Anda pelos pedaços da rope, sem copiar o texto inteiro.

use std::ops::Range;

use super::buffer::Buffer;

/// Ocorrências guardadas no máximo (arquivo enorme não trava a busca).
pub const MAX_MATCHES: usize = 100_000;

fn needle(query: &str, case_sensitive: bool) -> Vec<u8> {
    if case_sensitive {
        query.as_bytes().to_vec()
    } else {
        query.to_ascii_lowercase().into_bytes()
    }
}

/// Percorre as ocorrências (sem sobreposição) no trecho `range`, pelos
/// pedaços da rope: só uma janela do tamanho de um pedaço é copiada (e
/// posta em minúsculas sem caixa), nunca o texto inteiro. `f` devolve
/// `false` para parar.
fn scan(
    buffer: &Buffer,
    range: Range<usize>,
    q: &[u8],
    case_sensitive: bool,
    mut f: impl FnMut(Range<usize>) -> bool,
) {
    let keep = q.len() - 1;
    let mut window: Vec<u8> = Vec::new();
    // Byte do texto onde a janela começa; fim da última ocorrência.
    let (mut base, mut last_end) = (range.start, range.start);
    for chunk in buffer.chunks_in(range) {
        window.extend_from_slice(chunk);
        if !case_sensitive {
            window.make_ascii_lowercase();
        }
        // Recomeça depois da última ocorrência (sem sobrepor).
        let mut i = last_end.saturating_sub(base).min(window.len());
        while let Some(at) = find_bytes(&window[i..], q) {
            let start = base + i + at;
            i += at + q.len();
            last_end = start + q.len();
            if !f(start..last_end) {
                return;
            }
        }
        let cut = window.len().saturating_sub(keep);
        base += cut;
        window.drain(..cut);
    }
}

fn find_bytes(hay: &[u8], q: &[u8]) -> Option<usize> {
    let (&first, rest) = q.split_first()?;
    let mut from = 0;
    while let Some(i) = hay.get(from..)?.iter().position(|&b| b == first) {
        let at = from + i;
        if hay.get(at + 1..at + q.len()) == Some(rest) {
            return Some(at);
        }
        from = at + 1;
    }
    None
}

/// Todas as ocorrências de `query`, em ordem (até [`MAX_MATCHES`]).
#[must_use]
pub fn find_all(buffer: &Buffer, query: &str, case_sensitive: bool) -> Vec<Range<usize>> {
    if query.is_empty() {
        return Vec::new();
    }
    let q = needle(query, case_sensitive);
    let mut out = Vec::new();
    scan(buffer, 0..buffer.len(), &q, case_sensitive, |r| {
        out.push(r);
        out.len() < MAX_MATCHES
    });
    out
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
    let q = needle(query, case_sensitive);
    let from = buffer.clamp(from);
    let mut found = None;
    scan(buffer, from..buffer.len(), &q, case_sensitive, |r| {
        found = Some(r);
        false
    });
    found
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
    fn acha_ocorrencia_entre_pedacos_da_rope_sem_sobrepor() {
        // Texto grande: a rope parte em vários pedaços.
        let mut text = "ab".repeat(40_000);
        text.push_str("needle");
        text.push_str(&"é".repeat(5_000));
        text.push_str("NEEDLE");
        let b = Buffer::new(&text);
        assert!(
            b.chunks_in(0..b.len()).count() > 2,
            "precisa de vários pedaços"
        );
        let at = 80_000;
        let exact = find_all(&b, "needle", true);
        assert_eq!((exact.len(), exact.first()), (1, Some(&(at..at + 6))));
        assert_eq!(find_all(&b, "needle", false).len(), 2);
        assert_eq!(find_all(&b, "abab", true).len(), 20_000, "sem sobrepor");
        assert_eq!(
            next_from(&b, "needle", false, at + 1).unwrap().start,
            at + 6 + 10_000
        );
        let a = Buffer::new("aaa");
        assert_eq!(find_all(&a, "aa", true).first(), Some(&(0..2)));
        assert_eq!(find_all(&a, "aa", true).len(), 1);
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

//! Links `http://` e `https://` numa linha do terminal (dono, 2026-12-14,
//! como no Orca): clique direito abre o menu (abrir no navegador,
//! copiar); Ctrl+clique abre direto. Os caminhos ficam em `path_link`,
//! que recusa `://`, então os dois não se sobrepõem.

use std::ops::Range;

/// Um link achado na linha.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UrlHit {
    /// Colunas do link (sublinhado no hover).
    pub cols: Range<usize>,
    /// O link, sem a pontuação do fim da frase.
    pub url: String,
}

const SCHEMES: [&str; 2] = ["https://", "http://"];

/// Esquemas que um link marcado pelo programa (OSC 8) pode ter. O
/// endereço vem da saída do terminal, que qualquer programa ou máquina
/// remota escreve: `file://`, `smb://` e os esquemas que outros apps
/// registram no sistema não abrem com um clique.
const MARKED_SCHEMES: [&str; 3] = ["https://", "http://", "mailto:"];

/// O link marcado pelo programa pode ser aberto?
#[must_use]
pub fn may_open(url: &str) -> bool {
    MARKED_SCHEMES.iter().any(|s| {
        url.get(..s.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(s))
    }) && !url.chars().any(char::is_control)
}

/// Terminam um link.
fn stops(c: char) -> bool {
    c.is_whitespace() || c.is_control() || "\"'`<>|│".contains(c) || c == '\u{FDD0}'
}

/// O link que cobre a coluna `col` da linha.
#[must_use]
pub fn find_at(row: &[char], col: usize) -> Option<UrlHit> {
    find_all(row).into_iter().find(|h| h.cols.contains(&col))
}

/// Todos os links da linha, em ordem.
#[must_use]
pub fn find_all(row: &[char]) -> Vec<UrlHit> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < row.len() {
        let Some(scheme) = SCHEMES.iter().find(|s| starts_with(&row[i..], s)) else {
            i += 1;
            continue;
        };
        let end = row[i..]
            .iter()
            .position(|c| stops(*c))
            .map_or(row.len(), |n| i + n);
        let end = trim_end(&row[i..end]) + i;
        if end > i + scheme.len() {
            out.push(UrlHit {
                cols: i..end,
                url: row[i..end].iter().collect(),
            });
        }
        i = end.max(i + 1);
    }
    out
}

fn starts_with(chars: &[char], prefix: &str) -> bool {
    let mut it = chars.iter();
    prefix.chars().all(|p| it.next() == Some(&p))
}

/// Quanto do trecho fica: sem a pontuação final da frase e sem `)`/`]`
/// que fecham algo aberto antes do link (`(veja https://x)`).
fn trim_end(word: &[char]) -> usize {
    let mut end = word.len();
    while end > 0 {
        let c = word[end - 1];
        let unbalanced = |open: char, close: char| {
            c == close
                && word[..end].iter().filter(|x| **x == close).count()
                    > word[..end].iter().filter(|x| **x == open).count()
        };
        if ".,;:!?".contains(c) || unbalanced('(', ')') || unbalanced('[', ']') {
            end -= 1;
        } else {
            break;
        }
    }
    end
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chars(s: &str) -> Vec<char> {
        s.chars().collect()
    }

    #[test]
    fn link_marcado_so_abre_web_e_email() {
        assert!(may_open("https://exemplo.dev/a"));
        assert!(may_open("HTTP://exemplo.dev"));
        assert!(may_open("mailto:a@exemplo.dev"));
        for bad in [
            "file:///etc/passwd",
            "smb://host/share",
            "javascript:alert(1)",
            "vscode://x",
            "https://a\nb",
            "",
        ] {
            assert!(!may_open(bad), "{bad}");
        }
    }

    #[test]
    fn acha_o_link_e_tira_a_pontuacao_da_frase() {
        let row = chars("veja (https://exemplo.com/a?b=1). e http://x.io/p_(1),");
        let all = find_all(&row);
        let urls: Vec<&str> = all.iter().map(|h| h.url.as_str()).collect();
        assert_eq!(urls, ["https://exemplo.com/a?b=1", "http://x.io/p_(1)"]);
        assert_eq!(find_at(&row, 10).map(|h| h.cols), Some(6..31));
        assert_eq!(find_at(&row, 2), None);
    }

    #[test]
    fn so_o_esquema_nao_e_link() {
        assert!(find_all(&chars("https:// e http://")).is_empty());
        assert!(find_all(&chars("/home/a/b.rs:3")).is_empty());
    }
}

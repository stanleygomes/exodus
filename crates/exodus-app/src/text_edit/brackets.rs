//! O par do parêntese, colchete ou chave junto do cursor (o que vem logo
//! depois dele, senão o de logo antes). Conta a profundidade sem olhar
//! strings e comentários: barato e quase sempre certo.

/// Os dois lados do par em `text`, em bytes: o junto de `caret` e o que
/// fecha (ou abre) ele. Sem bracket junto do cursor ou sem par, `None`.
#[must_use]
pub fn match_bracket(text: &str, caret: usize) -> Option<(usize, usize)> {
    let at = |i: usize| text.as_bytes().get(i).copied();
    let here = at(caret)
        .filter(|b| kind(*b).is_some())
        .map(|b| (caret, b))
        .or_else(|| {
            let i = caret.checked_sub(1)?;
            at(i).filter(|b| kind(*b).is_some()).map(|b| (i, b))
        })?;
    let (pos, b) = here;
    let (open, close, forward) = kind(b)?;
    let other = if forward {
        scan(text.as_bytes()[pos + 1..].iter().copied(), open, close).map(|n| pos + 1 + n)
    } else {
        scan(text.as_bytes()[..pos].iter().rev().copied(), close, open).map(|n| pos - 1 - n)
    }?;
    Some((pos, other))
}

/// (abre, fecha, procurar para a frente).
const fn kind(b: u8) -> Option<(u8, u8, bool)> {
    match b {
        b'(' => Some((b'(', b')', true)),
        b'[' => Some((b'[', b']', true)),
        b'{' => Some((b'{', b'}', true)),
        b')' => Some((b'(', b')', false)),
        b']' => Some((b'[', b']', false)),
        b'}' => Some((b'{', b'}', false)),
        _ => None,
    }
}

/// Quantos bytes até o `close` que zera a profundidade (`same` aumenta).
fn scan(bytes: impl Iterator<Item = u8>, same: u8, close: u8) -> Option<usize> {
    let mut depth = 0usize;
    for (n, b) in bytes.enumerate() {
        if b == same {
            depth += 1;
        } else if b == close {
            if depth == 0 {
                return Some(n);
            }
            depth -= 1;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acha_o_par_dos_dois_lados() {
        let t = "f(a[1], {b})";
        assert_eq!(match_bracket(t, 1), Some((1, 11)), "antes do (");
        assert_eq!(match_bracket(t, 12), Some((11, 1)), "depois do )");
        assert_eq!(match_bracket(t, 3), Some((3, 5)), "o [ ganha do a");
        assert_eq!(match_bracket(t, 8), Some((8, 10)));
        assert_eq!(match_bracket("ab", 1), None);
        assert_eq!(match_bracket("(()", 0), None, "sem par");
    }
}

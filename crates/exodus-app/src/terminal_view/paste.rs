//! Colagem: divide colagens grandes em pedaços que cabem numa mensagem do
//! control. O bracketed paste é do server, que também neutraliza um
//! `ESC[201~` de dentro do texto (troca o ESC por espaço; ver
//! `tests/edges.rs`), então o texto vai como está.

/// Tamanho máximo do texto de um pedaço, já escapado em JSON. O server
/// aceita mensagens de até `max_message_bytes` (1 MiB no Rex 1.0); o
/// envelope do `block.event` cabe com folga na sobra.
pub const CHUNK_JSON_BYTES: usize = 256 * 1024;

/// Bytes que `c` ocupa numa string JSON (como o `serde_json` escreve).
const fn json_len(c: char) -> usize {
    match c {
        '"' | '\\' | '\n' | '\r' | '\t' | '\u{8}' | '\u{c}' => 2,
        c if (c as u32) < 0x20 => 6,
        c => c.len_utf8(),
    }
}

/// Divide `text` em pedaços de até `max_json` bytes escapados, na ordem e
/// sem partir caractere. Texto vazio = nenhum pedaço.
#[must_use]
pub fn chunks(text: &str, max_json: usize) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut start, mut size) = (0, 0);
    for (i, c) in text.char_indices() {
        let len = json_len(c);
        if size + len > max_json && i > start {
            out.push(&text[start..i]);
            (start, size) = (i, 0);
        }
        size += len;
    }
    if start < text.len() {
        out.push(&text[start..]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pedacos_respeitam_o_limite_e_a_ordem() {
        let text = "ação\"\n\u{1}".repeat(1000);
        let parts = chunks(&text, 100);
        assert!(parts.len() > 1);
        assert_eq!(parts.concat(), text);
        for p in &parts {
            assert!(serde_json::to_string(p).unwrap().len() - 2 <= 100);
        }
    }

    #[test]
    fn json_len_bate_com_o_serde() {
        for c in ['a', 'ç', '中', '"', '\\', '\n', '\u{1}', '\u{7f}', '😀'] {
            let s = c.to_string();
            assert_eq!(json_len(c), serde_json::to_string(&s).unwrap().len() - 2);
        }
    }

    #[test]
    fn texto_pequeno_ou_vazio() {
        assert_eq!(chunks("oi", 100), vec!["oi"]);
        assert!(chunks("", 100).is_empty());
        assert_eq!(chunks("中中", 3), vec!["中", "中"]);
    }
}

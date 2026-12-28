//! A limpeza ao salvar (`[editor]` do config, as duas desligadas por
//! padrão): tirar espaço e tab do fim das linhas e terminar o arquivo com
//! uma quebra. Vira trocas pequenas no texto, que seguem o cursor e
//! entram no desfazer. Markdown não perde o espaço do fim: dois espaços
//! lá são quebra de linha.

use std::ops::Range;

use exodus_core::config::Editor;
use gpui::Global;

/// As opções de salvar em uso (global do GPUI, posto pela casca).
pub struct ActiveEditor(pub Editor);

impl Global for ActiveEditor {}

/// As trocas que a limpeza pede em `text`.
#[must_use]
pub fn cleanup(text: &str, opts: &Editor, keep_trailing: bool) -> Vec<(Range<usize>, String)> {
    let mut edits = Vec::new();
    if opts.trim_trailing_whitespace && !keep_trailing {
        let mut at = 0;
        for line in text.split_inclusive('\n') {
            let body = line.trim_end_matches(['\n', '\r']);
            let kept = body.trim_end_matches([' ', '\t']);
            if kept.len() < body.len() {
                edits.push((at + kept.len()..at + body.len(), String::new()));
            }
            at += line.len();
        }
    }
    if opts.insert_final_newline && !text.is_empty() && !text.ends_with('\n') {
        let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
        edits.push((text.len()..text.len(), nl.to_owned()));
    }
    edits
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(text: &str, edits: &[(Range<usize>, String)]) -> String {
        let mut out = text.to_owned();
        let mut sorted = edits.to_vec();
        sorted.sort_by_key(|(r, _)| std::cmp::Reverse(r.start));
        for (r, t) in sorted {
            out.replace_range(r, &t);
        }
        out
    }

    #[test]
    fn tira_espaco_do_fim_e_poe_a_quebra() {
        let both = Editor {
            trim_trailing_whitespace: true,
            insert_final_newline: true,
        };
        let t = "a  \nb\t\r\nc ";
        assert_eq!(apply(t, &cleanup(t, &both, false)), "a\nb\r\nc\r\n");
        assert!(cleanup("a\n", &both, false).is_empty());
        assert!(cleanup("", &both, false).is_empty());
        assert_eq!(
            apply("a  ", &cleanup("a  ", &both, true)),
            "a  \n",
            "markdown"
        );
        assert!(
            cleanup("a  ", &Editor::default(), false).is_empty(),
            "desligado"
        );
    }
}

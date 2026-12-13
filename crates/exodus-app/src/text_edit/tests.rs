//! Testes do modelo do editor (sem janela).

use super::model::{Selection, TextModel};

fn typed(text: &str) -> TextModel {
    let mut m = TextModel::new("");
    for c in text.chars() {
        m.insert(&c.to_string());
    }
    m
}

#[test]
fn inserir_e_apagar() {
    let mut m = typed("olá");
    assert_eq!(m.text(), "olá");
    assert_eq!(m.selection(), Selection::caret(4));
    m.backspace(false);
    assert_eq!(m.text(), "ol");
    m.move_to(0, false);
    m.delete(false);
    assert_eq!(m.text(), "l");
    m.backspace(false);
    assert_eq!(m.text(), "l", "backspace no começo não faz nada");
}

#[test]
fn selecao_com_shift_e_troca_ao_digitar() {
    let mut m = TextModel::new("abc def");
    m.move_to(4, false);
    m.move_right(true, false);
    m.move_right(true, true);
    assert_eq!(m.selection(), Selection { anchor: 4, head: 7 });
    assert_eq!(m.selected_text().as_deref(), Some("def"));
    m.insert("X");
    assert_eq!(m.text(), "abc X");
    m.move_left(true, true);
    assert_eq!(m.selected_text().as_deref(), Some("X"));
    m.move_left(false, false);
    assert_eq!(
        m.selection(),
        Selection::caret(4),
        "← com seleção vai ao começo"
    );
}

#[test]
fn desfazer_agrupa_digitacao_e_refazer_volta() {
    let mut m = typed("abc");
    m.insert("\n");
    for c in "de".chars() {
        m.insert(&c.to_string());
    }
    assert_eq!(m.text(), "abc\nde");
    assert!(m.undo());
    assert_eq!(m.text(), "abc\n");
    assert!(m.undo());
    assert_eq!(m.text(), "abc");
    assert!(m.undo());
    assert_eq!(m.text(), "");
    assert!(!m.undo());
    assert!(m.redo());
    assert_eq!(m.text(), "abc");
    assert_eq!(m.selection(), Selection::caret(3));
    m.insert("!");
    assert!(!m.redo(), "editar apaga o refazer");
}

#[test]
fn backspace_seguido_e_um_passo_e_mover_fecha_o_grupo() {
    let mut m = typed("abcd");
    m.backspace(false);
    m.backspace(false);
    assert_eq!(m.text(), "ab");
    m.undo();
    assert_eq!(m.text(), "abcd");
    m.move_to(0, false);
    m.insert("x");
    m.move_to(5, false);
    m.insert("y");
    m.undo();
    assert_eq!(m.text(), "xabcd");
}

#[test]
fn utf8_multibyte_e_emoji() {
    let mut m = typed("ação 👍🏽");
    assert_eq!(m.text(), "ação 👍🏽");
    m.backspace(false);
    assert_eq!(m.text(), "ação ", "emoji com tom sai inteiro");
    m.move_left(false, false);
    m.move_left(false, false);
    m.backspace(false);
    assert_eq!(m.text(), "aço ");
    m.select(Selection {
        anchor: 2,
        head: 99,
    });
    let end = m.buffer().len();
    assert_eq!(
        m.selection(),
        Selection {
            anchor: 1,
            head: end
        },
        "meio do ç volta"
    );
}

#[test]
fn palavra_linha_tudo_recortar_e_colar() {
    let mut m = TextModel::new("um dois\ntres");
    m.select_word(4);
    assert_eq!(m.selected_text().as_deref(), Some("dois"));
    m.select_line(1);
    assert_eq!(m.selected_text().as_deref(), Some("um dois\n"));
    assert_eq!(m.cut().as_deref(), Some("um dois\n"));
    assert_eq!(m.text(), "tres");
    m.paste("a\nb ");
    assert_eq!(m.text(), "a\nb tres");
    m.undo();
    assert_eq!(m.text(), "tres");
    m.select_all();
    assert_eq!(m.selected_text().as_deref(), Some("tres"));
    m.backspace(true);
    assert_eq!(m.text(), "");
}

#[test]
fn composicao_do_ime() {
    let mut m = TextModel::new("x");
    m.move_to(1, false);
    m.replace_marked(1..1, "´", None);
    assert_eq!(m.marked(), Some(1..3));
    let marked = m.marked().unwrap();
    m.replace_marked(marked, "é", Some(2..2));
    assert_eq!(m.text(), "xé");
    assert_eq!(m.selection(), Selection::caret(3));
    m.insert("!");
    assert_eq!(m.text(), "x!", "texto confirmado troca o marcado");
    assert_eq!(m.marked(), None);
    m.undo();
    assert_eq!(m.text(), "x", "a composição não fica no desfazer");
}

#[test]
fn tecla_morta_confirmada_desfaz_inteira() {
    let mut m = typed("caf");
    m.replace_marked(3..3, "´", None);
    assert!(m.composing());
    m.replace_marked(m.marked().unwrap(), "é", None);
    m.unmark();
    assert_eq!(m.text(), "café");
    m.undo();
    assert_eq!(m.text(), "", "agrupa com a digitação; nunca volta \"caf´\"");
}

#[test]
fn desfazer_backspace_volta_o_cursor_sem_selecao() {
    let mut m = typed("abc");
    m.backspace(false);
    m.undo();
    assert_eq!(m.selection(), Selection::caret(3));
    m.insert("x");
    assert_eq!(m.text(), "abcx");
}

#[test]
fn crlf_backspace_apaga_a_quebra_inteira() {
    let mut m = TextModel::new("a\r\nb");
    m.move_to(3, false);
    m.backspace(false);
    assert_eq!(m.text(), "ab");
}

#[test]
fn recarga_de_fora_mantem_o_cursor_e_desfaz() {
    let mut m = TextModel::new("abcdef");
    m.move_to(4, false);
    m.set_text("ab");
    assert_eq!(m.selection(), Selection::caret(2));
    m.undo();
    assert_eq!(m.text(), "abcdef");
    let v = m.version();
    m.set_text("abcdef");
    assert_eq!(m.version(), v, "mesmo texto não conta como mudança");
    m.reset("novo");
    assert!(!m.undo(), "outro documento começa sem histórico");
}

#[test]
fn desfazer_durante_a_composicao_e_ignorado() {
    let mut m = typed("abc");
    m.move_to(0, false);
    m.replace_marked(0..0, "に", None);
    assert!(!m.undo(), "o IME compõe: nada a desfazer por cima");
    assert!(!m.redo());
    assert_eq!(m.text(), "にabc", "sem trocar trechos");
    assert!(m.composing());
    m.unmark();
    assert!(m.undo());
    assert_eq!(m.text(), "abc");
    assert!(m.undo());
    assert_eq!(m.text(), "");
}

#[test]
fn apagar_durante_a_composicao_confirma_antes() {
    let mut m = typed("abc");
    m.replace_marked(3..3, "に", Some(0..0));
    m.backspace(false);
    assert!(!m.composing());
    assert_eq!(m.text(), "abに", "o backspace apaga antes do cursor");
    m.undo();
    assert_eq!(m.text(), "abcに");
    m.undo();
    assert_eq!(m.text(), "", "a composição agrupa com a digitação, inteira");
}

#[test]
fn recarga_sem_edicao_troca_o_texto_sem_historico() {
    let mut m = TextModel::new("linha 1\nlinha 2\n");
    m.move_to(10, false);
    m.replace_clean("linha 1\nlinha 2\nlinha 3\n");
    assert_eq!(m.text(), "linha 1\nlinha 2\nlinha 3\n");
    assert!(!m.is_modified(), "conta como salvo");
    assert!(!m.undo(), "sem passo de desfazer");
    assert_eq!(m.selection().head, 10, "o cursor fica");
    m.replace_clean("x");
    assert_eq!(m.selection().head, 1, "ajustado ao texto menor");
}

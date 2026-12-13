//! Testes das operações de código e das várias seleções (sem janela).

use super::model::{Selection, TextModel};
use super::ops::CommentStyle;

fn at(text: &str, caret: usize) -> TextModel {
    let mut m = TextModel::new(text);
    m.move_to(caret, false);
    m
}

#[test]
fn muitos_cursores_digitam_e_desfazem_juntos() {
    let mut m = at("um\ndois\ntres", 0);
    m.add_selection(Selection::caret(3));
    m.add_selection(Selection::caret(8));
    m.insert("> ");
    assert_eq!(m.text(), "> um\n> dois\n> tres");
    assert_eq!(m.selections().len(), 3);
    m.backspace(false);
    assert_eq!(m.text(), ">um\n>dois\n>tres");
    assert!(m.undo());
    assert_eq!(m.text(), "> um\n> dois\n> tres");
    assert!(m.undo());
    assert_eq!(m.text(), "um\ndois\ntres");
    assert_eq!(m.selections().len(), 3, "o desfazer volta os cursores");
}

#[test]
fn ctrl_d_seleciona_a_palavra_e_as_proximas() {
    let mut m = at("foo bar foo baz foo", 1);
    assert!(m.select_next());
    assert_eq!(m.selected_text().as_deref(), Some("foo"));
    assert!(m.select_next());
    assert!(m.select_next());
    assert_eq!(m.selections().len(), 3);
    assert!(!m.select_next(), "todas já estão selecionadas");
    m.insert("x");
    assert_eq!(m.text(), "x bar x baz x");
}

#[test]
fn mover_e_duplicar_linhas() {
    let mut m = at("a\nb\nc", 2);
    m.move_lines(true);
    assert_eq!(m.text(), "b\na\nc");
    assert_eq!(m.selection(), Selection::caret(0));
    m.move_lines(true);
    assert_eq!(m.text(), "b\na\nc", "no topo não sobe");
    m.move_lines(false);
    m.move_lines(false);
    assert_eq!(m.text(), "a\nc\nb");
    m.duplicate_lines(false);
    assert_eq!(m.text(), "a\nc\nb\nb");
    assert_eq!(m.buffer().line_of(m.selection().head), 3);
    m.duplicate_lines(true);
    assert_eq!(m.text(), "a\nc\nb\nb\nb");
    assert_eq!(m.buffer().line_of(m.selection().head), 3);
    assert!(m.undo());
    assert_eq!(m.text(), "a\nc\nb\nb");
}

#[test]
fn mover_linha_com_crlf() {
    let mut m = at("a\r\nb\r\nc", 3);
    m.move_lines(true);
    assert_eq!(m.text(), "b\r\na\r\nc");
}

#[test]
fn comentar_e_descomentar() {
    let mut m = TextModel::new("fn a() {\n    x();\n\n    y();\n}");
    m.select(Selection {
        anchor: 9,
        head: 27,
    });
    m.toggle_comment(CommentStyle::Line("//"));
    assert_eq!(m.text(), "fn a() {\n    // x();\n\n    // y();\n}");
    m.toggle_comment(CommentStyle::Line("//"));
    assert_eq!(m.text(), "fn a() {\n    x();\n\n    y();\n}");
    let mut h = at("<p>oi</p>", 0);
    h.toggle_comment(CommentStyle::Block("<!--", "-->"));
    assert_eq!(h.text(), "<!-- <p>oi</p> -->");
    h.toggle_comment(CommentStyle::Block("<!--", "-->"));
    assert_eq!(h.text(), "<p>oi</p>");
}

#[test]
fn recuo_no_enter_tab_e_shift_tab() {
    let mut m = at("if x {}", 6);
    m.newline("    ", "{([");
    assert_eq!(m.text(), "if x {\n    \n}");
    assert_eq!(m.selection(), Selection::caret(11));
    let mut p = at("def f():", 8);
    p.newline("    ", ":");
    assert_eq!(p.text(), "def f():\n    ");
    let mut t = TextModel::new("a\nb");
    t.select_all();
    t.indent("  ");
    assert_eq!(t.text(), "  a\n  b");
    t.outdent("  ");
    assert_eq!(t.text(), "a\nb");
    let mut c = at("ab", 1);
    c.indent("\t");
    assert_eq!(c.text(), "a\tb");
}

#[test]
fn utf8_e_ir_para_linha() {
    let mut m = TextModel::new("ação\n日本語 x\n👍🏽 fim");
    m.goto_line(1, 2);
    m.insert("!");
    assert_eq!(m.text(), "ação\n日本!語 x\n👍🏽 fim");
    m.goto_line(2, 99);
    m.backspace(true);
    assert_eq!(m.text(), "ação\n日本!語 x\n👍🏽 ");
    m.goto_line(0, 0);
    m.add_selection(Selection::caret(m.buffer().len()));
    m.insert("é");
    assert_eq!(m.text(), "éação\n日本!語 x\n👍🏽 é");
}

#[test]
fn modificado_some_ao_salvar_e_volta_ao_desfazer() {
    let mut m = TextModel::new("x");
    assert!(!m.is_modified());
    m.insert("a");
    assert!(m.is_modified());
    m.mark_saved();
    assert!(!m.is_modified());
    m.insert("b");
    assert!(m.is_modified());
    m.undo();
    assert!(!m.is_modified(), "voltou ao salvo");
    m.undo();
    assert!(m.is_modified());
}

#[test]
fn colar_uma_linha_por_cursor() {
    let mut m = at("a\nb", 1);
    m.add_selection(Selection::caret(3));
    m.paste("1\n2");
    assert_eq!(m.text(), "a1\nb2");
}

#[test]
fn trocas_sobrepostas_viram_uma_so() {
    // Ctrl+Backspace com 2 cursores na mesma palavra.
    let mut m = at("hello world", 4);
    m.add_selection(Selection::caret(5));
    m.backspace(true);
    assert_eq!(m.text(), " world");
    m.undo();
    assert_eq!(m.text(), "hello world");
}

#[test]
fn descomentar_bloco_com_abertura_e_fecho_colados() {
    let mut h = at("<!--->", 0);
    h.toggle_comment(CommentStyle::Block("<!--", "-->"));
    assert_eq!(h.text(), "");
    let mut c = at("/*/", 0);
    c.toggle_comment(CommentStyle::Block("/*", "*/"));
    assert_eq!(c.text(), "");
}

#[test]
fn mover_linhas_inteiras_mantem_o_bloco() {
    let mut m = TextModel::new("a\nb\nc\nd");
    m.select(Selection { anchor: 0, head: 4 });
    m.move_lines(false);
    assert_eq!(m.text(), "c\na\nb\nd");
    assert_eq!(m.selection(), Selection { anchor: 2, head: 6 });
    m.move_lines(true);
    assert_eq!(m.text(), "a\nb\nc\nd");
    assert_eq!(m.selection(), Selection { anchor: 0, head: 4 });
}

#[test]
fn duplicar_com_muitos_cursores_soma_os_deslocamentos() {
    let mut m = at("a\nb\nc", 0);
    m.add_selection(Selection::caret(4));
    m.duplicate_lines(false);
    assert_eq!(m.text(), "a\na\nb\nc\nc");
    let carets: Vec<usize> = m.selections().iter().map(|s| s.head).collect();
    assert_eq!(carets, [2, 8], "cada cursor na sua cópia de baixo");
}

#[test]
fn colar_em_arquivo_crlf_normaliza_as_quebras() {
    let mut m = at("a\r\nb", 1);
    m.paste("x\ny\r\nz");
    assert_eq!(m.text(), "ax\r\ny\r\nz\r\nb");
    let mut u = at("a\nb", 1);
    u.paste("x\r\ny");
    assert_eq!(u.text(), "ax\ny\nb");
}

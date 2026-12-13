use super::*;
use crate::text_edit::model::TextModel;

/// Cada caractere 1, os largos (CJK) 2.
fn mono(c: char) -> f32 {
    if c > '\u{2E80}' { 2.0 } else { 1.0 }
}

fn layout(text: &str, width: f32) -> (Buffer, Layout) {
    let b = Buffer::new(text);
    let mut l = Layout::default();
    l.update(&b, 0, &[], Some(width), &mut mono);
    (b, l)
}

fn texts(b: &Buffer, l: &Layout) -> Vec<String> {
    (0..l.row_count())
        .map(|i| b.slice(l.row(b, i).unwrap().range))
        .collect()
}

#[test]
fn quebra_depois_do_espaco() {
    let (b, l) = layout("um dois tres quatro", 9.0);
    assert_eq!(texts(&b, &l), ["um dois ", "tres ", "quatro"]);
}

#[test]
fn palavra_maior_que_a_largura_quebra_no_meio() {
    let (b, l) = layout("abcdefghij", 4.0);
    assert_eq!(texts(&b, &l), ["abcd", "efgh", "ij"]);
}

#[test]
fn largos_e_linhas_vazias() {
    let (b, l) = layout("日本語です\n\nx", 5.0);
    assert_eq!(texts(&b, &l), ["日本", "語で", "す", "", "x"]);
    assert_eq!(l.row(&b, 3).unwrap().line, 1);
}

#[test]
fn cursor_na_quebra_fica_embaixo_e_no_fim_da_linha_fica_nela() {
    let (b, l) = layout("abcd efgh\nij", 5.0);
    assert_eq!(texts(&b, &l), ["abcd ", "efgh", "ij"]);
    assert_eq!(l.row_of(&b, 5), 1);
    assert_eq!(l.row_of(&b, 9), 1, "fim da linha lógica");
    assert_eq!(l.row_of(&b, 10), 2);
    assert!((l.x_of(&b, 7) - 2.0).abs() < 1e-6);
}

#[test]
fn subir_descer_e_home_end_visuais() {
    let (b, l) = layout("abcd efgh\nij", 5.0);
    assert_eq!(l.vertical(&b, 2, 1, 2.0), 7);
    assert_eq!(l.vertical(&b, 7, 1, 2.0), 12);
    assert_eq!(l.vertical(&b, 2, -1, 2.0), 0);
    assert_eq!(l.vertical(&b, 11, 1, 1.0), b.len());
    assert_eq!(l.row_bounds(&b, 1), 0..4, "End na quebra fica antes dela");
    assert_eq!(l.row_bounds(&b, 6), 5..9);
}

#[test]
fn so_refaz_quando_muda() {
    let (b, mut l) = layout("abc", 10.0);
    assert!(!l.update(&b, 0, &[], Some(10.0), &mut mono));
    assert!(l.update(&b, 0, &[], Some(2.0), &mut mono));
    assert!(l.update(&b, 1, &[], Some(2.0), &mut mono));
}

#[test]
fn sem_quebra_uma_linha_por_linha_e_nada_medido() {
    let b = Buffer::new("uma linha bem comprida\noutra");
    let mut l = Layout::default();
    let mut calls = 0;
    let mut measure = |c: char| {
        calls += 1;
        mono(c)
    };
    l.update(&b, 0, &[], None, &mut measure);
    assert_eq!(texts(&b, &l), ["uma linha bem comprida", "outra"]);
    assert_eq!(l.rewrapped(), 0);
    assert!(calls <= 3, "só a largura de referência");
    assert_eq!(l.row_of(&b, 25), 1);
}

/// Editar uma linha não refaz as outras (quebra incremental).
#[test]
fn editar_uma_linha_so_refaz_ela() {
    let text: String = (0..1000)
        .map(|i| format!("linha {i} com texto\n"))
        .collect();
    let mut m = TextModel::new(&text);
    let mut l = Layout::default();
    let changes = m.take_changes();
    l.update(m.buffer(), m.version(), &changes, Some(8.0), &mut mono);
    assert_eq!(l.rewrapped(), 1001);
    m.goto_line(500, 3);
    m.insert("XYZ");
    let changes = m.take_changes();
    l.update(m.buffer(), m.version(), &changes, Some(8.0), &mut mono);
    assert_eq!(l.rewrapped(), 1, "só a linha editada");
    m.insert("\n");
    let changes = m.take_changes();
    l.update(m.buffer(), m.version(), &changes, Some(8.0), &mut mono);
    assert_eq!(l.rewrapped(), 2, "a linha partida em duas");
    let mut fresh = Layout::default();
    fresh.update(m.buffer(), 99, &[], Some(8.0), &mut mono);
    assert_eq!(texts(m.buffer(), &l), texts(m.buffer(), &fresh));
    assert!(m.undo() && m.undo());
    let changes = m.take_changes();
    assert_eq!(changes.len(), 2);
    l.update(m.buffer(), m.version(), &changes, Some(8.0), &mut mono);
    assert!(l.rewrapped() <= 2);
    let mut fresh = Layout::default();
    fresh.update(m.buffer(), 100, &[], Some(8.0), &mut mono);
    assert_eq!(texts(m.buffer(), &l), texts(m.buffer(), &fresh));
}

use super::*;
use crate::text_edit::measure::Measure;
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

/// Fonte proporcional com kerning: "V" depois de "A" encosta 0,5.
struct Kern {
    lines: usize,
}

impl Measure for Kern {
    fn char_width(&mut self, c: char) -> f32 {
        if c == 'i' { 1.0 } else { 2.0 }
    }

    fn line_xs(&mut self, line: &str) -> Vec<f32> {
        self.lines += 1;
        let mut out = vec![0.0];
        let mut prev = None;
        for c in line.chars() {
            let kern = if prev == Some('A') && c == 'V' {
                -0.5
            } else {
                0.0
            };
            let x = out.last().copied().unwrap_or(0.0);
            // O kerning puxa o próprio "V" para trás.
            if let Some(last) = out.last_mut() {
                *last = x + kern;
            }
            out.push(x + kern + self.char_width(c));
            prev = Some(c);
        }
        out
    }
}

#[test]
fn proporcional_usa_a_linha_moldada() {
    let b = Buffer::new("AVi\nxx");
    let mut l = Layout::default();
    let mut k = Kern { lines: 0 };
    l.update(&b, 0, &[], None, &mut k);
    assert_eq!(k.lines, 2);
    // A=2, V encosta (1,5), i=1: o cursor depois do "V" fica em 3,5.
    assert!((l.x_of(&b, 2) - 3.5).abs() < 1e-6, "{}", l.x_of(&b, 2));
    assert!((l.x_of(&b, 3) - 4.5).abs() < 1e-6);
    assert_eq!(l.offset_at(&b, 0, 3.4), 2);
    assert_eq!(l.offset_at(&b, 0, 100.0), 3);
}

#[test]
fn proporcional_so_molda_a_linha_editada() {
    let text: String = (0..1000).map(|i| format!("linha {i}\n")).collect();
    let mut m = TextModel::new(&text);
    let mut l = Layout::default();
    let mut k = Kern { lines: 0 };
    let changes = m.take_changes();
    l.update(m.buffer(), m.version(), &changes, Some(12.0), &mut k);
    assert_eq!(l.shaped(), 1001);
    m.goto_line(500, 3);
    m.insert("AV");
    let changes = m.take_changes();
    l.update(m.buffer(), m.version(), &changes, Some(12.0), &mut k);
    assert_eq!((l.shaped(), l.rewrapped()), (1, 1), "só a linha editada");
    let mut fresh = Layout::default();
    fresh.update(m.buffer(), 99, &[], Some(12.0), &mut Kern { lines: 0 });
    assert_eq!(texts(m.buffer(), &l), texts(m.buffer(), &fresh));
}

#[test]
fn mono_nao_molda_nada() {
    let b = Buffer::new("abc\ndef");
    let mut l = Layout::default();
    l.update(&b, 0, &[], Some(10.0), &mut mono);
    assert_eq!(l.shaped(), 0);
}

//! Compatibilidade com o snapshot do Rex (M1, plano A).
//!
//! Fixtures gravadas de um rex server isolado por
//! `scripts/term-capture-fixture.py`: snapshot `GHOSTSNP` + o resto do data
//! stream + `rex capture` do mesmo bloco no fim.

#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

use std::path::PathBuf;

use exodus_term::{Cell, CellFlags, Frame, Rgb, Term};

fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/term")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Restaura o snapshot e alimenta o resto do stream, como o app fará.
fn replay(name: &str) -> Term {
    let snapshot = fixture(&format!("{name}.snapshot.bin"));
    assert!(snapshot.starts_with(b"GHOSTSNP"));
    let mut term = Term::new(10, 5, 10_000_000).unwrap();
    let used = term.restore_snapshot(&snapshot).unwrap();
    assert_eq!(used, snapshot.len(), "o snapshot termina no 1º APC do Rex");
    term.feed(&fixture(&format!("{name}.output.bin")));
    term
}

fn normalize(text: &str) -> String {
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    lines.join("\n").trim_end().to_owned()
}

fn capture(name: &str) -> String {
    normalize(&String::from_utf8(fixture(&format!("{name}.capture.txt"))).unwrap())
}

#[test]
fn snapshot_do_shell_bate_com_rex_capture() {
    let term = replay("shell");
    assert_eq!(term.size().unwrap(), (80, 24));
    assert_eq!(normalize(&term.screen_text().unwrap()), capture("shell"));
    // O que veio antes da conexão só pode ter vindo do snapshot.
    let output = String::from_utf8_lossy(&fixture("shell.output.bin")).into_owned();
    assert!(!output.contains("unicode:"));
    assert!(
        term.screen_text()
            .unwrap()
            .contains("unicode: café 中文 🚀 ok")
    );
}

#[test]
fn snapshot_na_tela_alternativa_bate_com_rex_capture() {
    let term = replay("alt");
    assert_eq!(normalize(&term.screen_text().unwrap()), capture("alt"));
}

fn find<'a>(frame: &'a Frame, needle: &str) -> (usize, &'a [Cell]) {
    let (y, row) = frame
        .rows()
        .iter()
        .enumerate()
        .find(|(_, row)| row.text().starts_with(needle))
        .unwrap_or_else(|| panic!("{needle:?} não está na viewport:\n{}", frame.text()));
    (y, row.cells())
}

#[test]
fn cores_e_atributos_depois_do_snapshot() {
    let mut term = replay("shell");
    let blue = term.palette_color(4).unwrap();
    let frame = term.frame().unwrap();
    assert!(frame.is_full_redraw());
    let (_, cells) = find(frame, "after snapshot");
    assert_eq!(cells[0].ch, 'a');
    assert_eq!(cells[0].fg, blue);
    assert!(cells[0].flags.contains(CellFlags::BOLD));
    assert!(cells[0].flags.contains(CellFlags::DEFAULT_BG));
    assert_eq!(cells[15].ch, '✓');
    assert!(!cells[15].flags.contains(CellFlags::BOLD));
    let cursor = frame.cursor();
    assert!(cursor.visible);
    assert_eq!(cursor.pos.map(|p| p.0), Some(2));
}

#[test]
fn cores_e_atributos_vindos_do_snapshot() {
    let mut term = replay("shell");
    term.scroll_to_top();
    let red = term.palette_color(1).unwrap();
    let orange = term.palette_color(208).unwrap();
    let frame = term.frame().unwrap();
    let (_, cells) = find(frame, "red bold green");
    assert_eq!(cells[0].fg, red);
    assert!(cells[4].flags.contains(CellFlags::BOLD));
    assert!(cells[15].flags.contains(CellFlags::UNDERLINE));
    assert!(cells[15].flags.contains(CellFlags::ITALIC));
    let (_, cells) = find(frame, "inverse 256 rgb");
    assert!(cells[0].flags.contains(CellFlags::INVERSE));
    assert_eq!(cells[0].fg, frame.background());
    assert_eq!(cells[8].fg, orange);
    assert_eq!(cells[12].fg, Rgb::new(10, 20, 30));
    assert_eq!(cells[12].bg, Rgb::new(200, 100, 50));
    assert!(!cells[12].flags.contains(CellFlags::DEFAULT_BG));
}

#[test]
fn largos_vindos_do_snapshot() {
    let mut term = replay("shell");
    term.scroll_to_top();
    let frame = term.frame().unwrap();
    let (_, cells) = find(frame, "unicode:");
    assert_eq!(cells[14].ch, '中');
    assert!(cells[14].flags.contains(CellFlags::WIDE));
    assert!(cells[15].flags.contains(CellFlags::SPACER));
    assert_eq!(cells[19].ch, '🚀');
    assert!(cells[19].flags.contains(CellFlags::WIDE));
}

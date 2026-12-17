//! Comportamento do `Term` sem servidor: dirty, tema, seleção, scroll.

#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

use exodus_term::{CellFlags, CursorShape, GridPos, Rgb, Term, TermEvent, Theme};

fn term() -> Term {
    Term::new(20, 5, 1_000_000).unwrap()
}

#[test]
fn so_linhas_alteradas_ficam_sujas() {
    let mut t = term();
    t.feed(b"um\r\ndois\r\ntres");
    let frame = t.frame().unwrap();
    assert!(frame.is_full_redraw());
    assert_eq!(frame.dirty_rows(), &[0, 1, 2, 3, 4]);
    assert_eq!(frame.rows()[1].text(), "dois");
    let frame = t.frame().unwrap();
    assert!(frame.dirty_rows().is_empty());
    t.feed(b"\x1b[2;1Hxx");
    let frame = t.frame().unwrap();
    assert!(!frame.is_full_redraw());
    // A linha 1 mudou; a 2 perdeu o cursor. As outras ficam limpas.
    assert_eq!(frame.dirty_rows(), &[1, 2]);
    assert_eq!(frame.rows()[1].text(), "xxis");
    assert_eq!(frame.rows()[0].text(), "um");
}

#[test]
fn tema_muda_cores_padrao_e_paleta() {
    let mut t = term();
    t.feed(b"\x1b[31mr\x1b[0md");
    t.set_theme(Theme {
        foreground: Some(Rgb::new(201, 202, 203)),
        background: Some(Rgb::new(4, 5, 6)),
        cursor: Some(Rgb::new(7, 8, 9)),
        palette: vec![(1, Rgb::new(250, 0, 0))],
    })
    .unwrap();
    let frame = t.frame().unwrap();
    assert_eq!(frame.background(), Rgb::new(4, 5, 6));
    let cells = frame.rows()[0].cells();
    assert_eq!(cells[0].fg, Rgb::new(250, 0, 0));
    assert_eq!(cells[1].fg, Rgb::new(201, 202, 203));
    assert_eq!(cells[1].bg, Rgb::new(4, 5, 6));
    assert_eq!(frame.cursor().color, Some(Rgb::new(7, 8, 9)));
    assert!(t.frame().unwrap().dirty_rows().is_empty());
}

#[test]
fn selecao_vira_texto_e_marca_celulas() {
    let mut t = term();
    t.feed(b"alpha beta\r\ngamma");
    t.select(GridPos::new(6, 0), GridPos::new(2, 1), false)
        .unwrap();
    assert_eq!(t.selection_text().unwrap().as_deref(), Some("beta\ngam"));
    let frame = t.frame().unwrap();
    let row = frame.rows()[0].cells();
    assert!(!row[5].flags.contains(CellFlags::SELECTED));
    assert!(row[6].flags.contains(CellFlags::SELECTED));
    t.clear_selection().unwrap();
    assert_eq!(t.selection_text().unwrap(), None);
    t.select_all().unwrap();
    assert_eq!(
        t.selection_text().unwrap().as_deref(),
        Some("alpha beta\ngamma")
    );
}

#[test]
fn soft_wrap_volta_inteiro_na_copia() {
    let mut t = term();
    t.feed(b"0123456789abcdefghijKLM");
    t.select(GridPos::new(0, 0), GridPos::new(2, 1), false)
        .unwrap();
    assert_eq!(
        t.selection_text().unwrap().as_deref(),
        Some("0123456789abcdefghijKLM")
    );
}

#[test]
fn grafema_composto_fica_inteiro() {
    let mut t = term();
    t.feed("👍🏽!".as_bytes());
    let frame = t.frame().unwrap();
    let row = &frame.rows()[0];
    let cell = row.cells()[0];
    assert!(cell.is_cluster());
    assert_eq!(cell.ch, '👍');
    assert_eq!(row.cluster(&cell), "👍🏽");
    assert_eq!(row.text(), "👍🏽!");
}

#[test]
fn eventos_titulo_sino_e_respostas_descartadas() {
    let mut t = term();
    t.feed(b"\x1b]2;meu titulo\x07\x07\x1b[c\x1b[6n");
    assert_eq!(t.title(), "meu titulo");
    assert_eq!(
        t.take_events(),
        vec![TermEvent::Title("meu titulo".into()), TermEvent::Bell]
    );
    assert!(t.take_events().is_empty());
}

#[test]
fn cursor_forma_e_visibilidade() {
    let mut t = term();
    t.feed(b"ab\x1b[5 q");
    let c = t.frame().unwrap().cursor();
    assert_eq!(c.pos, Some((2, 0)));
    assert_eq!(c.shape, CursorShape::Bar);
    assert!(c.visible);
    t.feed(b"\x1b[?25l");
    assert!(!t.frame().unwrap().cursor().visible);
}

#[test]
fn resize_e_scrollback() {
    let mut t = term();
    for i in 0..30 {
        t.feed(format!("linha {i}\r\n").as_bytes());
    }
    let bar = t.scrollbar().unwrap();
    assert_eq!(bar.len, 5);
    assert!(bar.total > 25);
    t.scroll(-3);
    let frame = t.frame().unwrap();
    assert_eq!(frame.rows()[0].text(), "linha 23");
    assert_eq!(frame.cursor().pos, None);
    t.scroll_to_bottom();
    t.resize(40, 10).unwrap();
    assert_eq!(t.size().unwrap(), (40, 10));
    let frame = t.frame().unwrap();
    assert!(frame.is_full_redraw());
    assert_eq!(frame.rows().len(), 10);
    assert_eq!(frame.cols(), 40);
}

#[test]
fn snapshot_invalido_vira_erro() {
    let mut t = term();
    assert!(t.restore_snapshot(b"GHOSTSNPlixo").is_err());
    assert!(t.restore_snapshot(b"").is_err());
    t.feed(b"ainda funciona");
    assert_eq!(t.frame().unwrap().rows()[0].text(), "ainda funciona");
}

#[test]
fn snapshot_proprio_ida_e_volta() {
    let mut t = term();
    t.feed(b"\x1b[1mnegrito\x1b[0m");
    let bytes = t.encode_snapshot().unwrap();
    let mut u = Term::new(5, 2, 0).unwrap();
    u.restore_snapshot(&bytes).unwrap();
    assert_eq!(u.size().unwrap(), (20, 5));
    let frame = u.frame().unwrap();
    assert_eq!(frame.rows()[0].text(), "negrito");
    assert!(frame.rows()[0].cells()[0].flags.contains(CellFlags::BOLD));
}

#[test]
fn modos_de_mouse_e_tela_alternativa() {
    let mut t = term();
    assert!(!t.mouse_tracking().unwrap());
    assert!(!t.alt_screen().unwrap());
    t.feed(b"\x1b[?1049h\x1b[?1002h");
    assert!(t.mouse_tracking().unwrap());
    assert!(t.alt_screen().unwrap());
    t.feed(b"\x1b[?1002l\x1b[?1049l");
    assert!(!t.mouse_tracking().unwrap());
    assert!(!t.alt_screen().unwrap());
}

#[test]
fn selecionar_suja_a_linha() {
    let mut t = term();
    t.feed(b"abc\r\ndef");
    t.frame().unwrap();
    t.select(GridPos::new(0, 1), GridPos::new(1, 1), false)
        .unwrap();
    let frame = t.frame().unwrap();
    assert!(frame.dirty_rows().contains(&1));
    assert!(
        frame.rows()[1].cells()[0]
            .flags
            .contains(CellFlags::SELECTED)
    );
}

#[test]
fn osc52_vira_copia_para_a_area_de_transferencia() {
    let mut t = term();
    // "olá" em base64; `c` = área de transferência, `p` = seleção primária.
    t.feed(b"\x1b]52;c;b2zDoQ==\x07\x1b]52;p;b2zDoQ==\x07\x1b]52;c;\x07");
    assert_eq!(
        t.take_events(),
        vec![
            TermEvent::Clipboard {
                primary: false,
                text: "olá".into()
            },
            TermEvent::Clipboard {
                primary: true,
                text: "olá".into()
            },
        ]
    );
}

#[test]
fn selecao_presa_ao_conteudo_atravessa_a_rolagem() {
    let mut t = Term::new(20, 3, 1 << 20).unwrap();
    for i in 0..10 {
        t.feed(format!("linha {i}\r\n").as_bytes());
    }
    // Viewport no fim: "linha 8", "linha 9", "". Rola 4 para cima.
    t.scroll(-4);
    let start = t.screen_pos(GridPos::new(0, 0));
    assert_eq!(start.row, 4);
    t.scroll_to_bottom();
    let end = t.screen_pos(GridPos::new(6, 1));
    t.select_screen(start, end).unwrap();
    assert_eq!(
        t.selection_text().unwrap().as_deref(),
        Some("linha 4\nlinha 5\nlinha 6\nlinha 7\nlinha 8\nlinha 9")
    );
}

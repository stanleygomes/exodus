use exodus_term::{SearchMatch, SearchPos};

use super::{FindState, Span};

fn m(row: u64, col: u16, end_row: u64, end_col: u16) -> SearchMatch {
    SearchMatch {
        start: SearchPos { row, col },
        end: SearchPos {
            row: end_row,
            col: end_col,
        },
    }
}

fn opened(matches: Vec<SearchMatch>) -> FindState {
    let mut f = FindState::default();
    f.open();
    f.set_query("x");
    let _ = f.apply_matches(matches);
    f
}

#[test]
fn comeca_na_mais_nova_e_conta() {
    let f = opened(vec![m(1, 0, 1, 2), m(5, 0, 5, 2), m(9, 0, 9, 2)]);
    assert_eq!(f.current_match(), Some(m(9, 0, 9, 2)));
    assert_eq!(f.counter(), "1 de 3");
}

#[test]
fn proxima_sobe_anterior_desce_e_dao_a_volta() {
    let mut f = opened(vec![m(1, 0, 1, 2), m(5, 0, 5, 2), m(9, 0, 9, 2)]);
    assert_eq!(f.older(), Some(m(5, 0, 5, 2)));
    assert_eq!(f.counter(), "2 de 3");
    assert_eq!(f.older(), Some(m(1, 0, 1, 2)));
    assert_eq!(f.older(), Some(m(9, 0, 9, 2)));
    assert_eq!(f.newer(), Some(m(1, 0, 1, 2)));
    assert_eq!(f.counter(), "3 de 3");
}

#[test]
fn saida_nova_mantem_a_atual() {
    let mut f = opened(vec![m(1, 0, 1, 2), m(5, 0, 5, 2)]);
    let _ = f.older();
    // Chegou uma ocorrência nova embaixo: a atual não pula.
    let scrolled = f.apply_matches(vec![m(1, 0, 1, 2), m(5, 0, 5, 2), m(20, 0, 20, 2)]);
    assert_eq!(scrolled, None);
    assert_eq!(f.current_match(), Some(m(1, 0, 1, 2)));
    assert_eq!(f.counter(), "3 de 3");
}

#[test]
fn texto_novo_recomeca() {
    let mut f = opened(vec![m(1, 0, 1, 2)]);
    assert!(f.push("y"));
    assert_eq!(f.query(), "xy");
    assert_eq!(f.current_match(), None);
    f.set_running(false);
    assert_eq!(f.counter(), "nenhum");
    assert!(f.backspace());
    assert!(!f.set_query("x\nresto"));
    f.set_running(true);
    assert_eq!(f.counter(), "…");
}

#[test]
fn destaques_na_viewport_inclusive_linha_quebrada() {
    let mut f = opened(vec![m(2, 3, 2, 5), m(9, 8, 10, 1), m(30, 0, 30, 1)]);
    let _ = f.older(); // atual = a quebrada
    let spans = f.spans(8, 5, 10);
    assert_eq!(
        spans,
        vec![
            Span {
                row: 1,
                col: 8,
                len: 2,
                current: true
            },
            Span {
                row: 2,
                col: 0,
                len: 2,
                current: true
            },
        ]
    );
    // Viewport no topo: só a primeira.
    let top = f.spans(0, 5, 10);
    assert_eq!(top.len(), 1);
    assert_eq!((top[0].row, top[0].col, top[0].len), (2, 3, 3));
    assert!(!top[0].current);
}

#[test]
fn fechada_nao_destaca() {
    let mut f = opened(vec![m(0, 0, 0, 1)]);
    f.close();
    assert!(f.spans(0, 5, 10).is_empty());
    assert!(!f.is_open());
}

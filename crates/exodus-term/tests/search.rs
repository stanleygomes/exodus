//! Busca no `Term` sem servidor: histórico, linha quebrada, caractere
//! largo, maiúsculas, rolagem até a ocorrência e saída nova durante a busca.

#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

use std::time::{Duration, Instant};

use exodus_term::{SearchMatch, SearchOptions, SearchPos, SearchProgress, Term};

fn run(t: &mut Term) -> Vec<SearchMatch> {
    while t.search_step(64).unwrap() == SearchProgress::Running {}
    t.search_matches().unwrap()
}

fn pos(row: u64, col: u16) -> SearchPos {
    SearchPos { row, col }
}

/// 200 linhas numa tela de 5: quase tudo no histórico.
fn with_history() -> Term {
    let mut t = Term::new(40, 5, 1_000_000).unwrap();
    for i in 0..200 {
        let line = if i % 50 == 7 {
            format!("linha {i} agulha aqui\r\n")
        } else {
            format!("linha {i}\r\n")
        };
        t.feed(line.as_bytes());
    }
    t
}

#[test]
fn acha_todas_no_historico_em_ordem() {
    let mut t = with_history();
    t.search_set("agulha", SearchOptions::default()).unwrap();
    let found = run(&mut t);
    let rows: Vec<u64> = found.iter().map(|m| m.start.row).collect();
    assert_eq!(rows, vec![7, 57, 107, 157]);
    // "linha 7 " tem 8 colunas; "agulha" vai da 8 à 13.
    assert_eq!(
        found[0],
        SearchMatch {
            start: pos(7, 8),
            end: pos(7, 13)
        }
    );
}

#[test]
fn rola_ate_a_ocorrencia_e_nao_mexe_se_ja_visivel() {
    let mut t = with_history();
    t.search_set("agulha", SearchOptions::default()).unwrap();
    let found = run(&mut t);
    for m in &found {
        t.scroll_to_row(m.start.row).unwrap();
        let bar = t.scrollbar().unwrap();
        assert!(m.start.row >= bar.offset && m.start.row < bar.offset + bar.len);
        // A linha da ocorrência na viewport tem o texto procurado.
        let y = usize::try_from(m.start.row - bar.offset).unwrap();
        assert!(t.frame().unwrap().rows()[y].text().contains("agulha"));
    }
    let before = t.scrollbar().unwrap();
    t.scroll_to_row(before.offset + 1).unwrap();
    assert_eq!(t.scrollbar().unwrap(), before);
}

#[test]
fn acha_em_linha_quebrada() {
    let mut t = Term::new(10, 4, 1_000_000).unwrap();
    // "abcdefgh" + "agulha" = 14 colunas: quebra depois de "ag".
    t.feed(b"abcdefghagulha\r\n");
    t.search_set("agulha", SearchOptions::default()).unwrap();
    let found = run(&mut t);
    assert_eq!(found.len(), 1);
    let m = found[0];
    assert_eq!((m.start.col, m.end.col), (8, 3));
    assert_eq!(m.end.row, m.start.row + 1);
}

#[test]
fn caractere_largo_ocupa_duas_celulas() {
    let mut t = Term::new(20, 4, 1_000_000).unwrap();
    t.feed("ab日本cd\r\n".as_bytes());
    t.search_set("日本", SearchOptions::default()).unwrap();
    let found = run(&mut t);
    assert_eq!(found.len(), 1);
    // 日 nas colunas 2-3, 本 nas 4-5.
    assert_eq!((found[0].start.col, found[0].end.col), (2, 5));
    t.search_set("本c", SearchOptions::default()).unwrap();
    let found = run(&mut t);
    assert_eq!((found[0].start.col, found[0].end.col), (4, 6));
}

#[test]
fn maiusculas_opcionais() {
    let mut t = Term::new(30, 4, 1_000_000).unwrap();
    t.feed(b"Rust rust RUST\r\n");
    t.search_set("rust", SearchOptions::default()).unwrap();
    assert_eq!(run(&mut t).len(), 3);
    let exact = SearchOptions {
        case_sensitive: true,
    };
    t.search_set("rust", exact).unwrap();
    let found = run(&mut t);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].start.col, 5);
}

#[test]
fn saida_nova_entra_na_busca_e_vazio_limpa() {
    let mut t = with_history();
    t.search_set("agulha", SearchOptions::default()).unwrap();
    assert_eq!(run(&mut t).len(), 4);
    t.feed(b"mais uma agulha\r\n");
    assert_eq!(run(&mut t).len(), 5);
    t.search_set("", SearchOptions::default()).unwrap();
    assert!(run(&mut t).is_empty());
}

#[test]
fn snapshot_novo_mantem_a_busca() {
    let mut t = with_history();
    let snap = t.encode_snapshot().unwrap();
    t.search_set("agulha", SearchOptions::default()).unwrap();
    assert_eq!(run(&mut t).len(), 4);
    t.restore_snapshot(&snap).unwrap();
    assert_eq!(run(&mut t).len(), 4);
}

/// 10 mil linhas: os passos são curtos (não travam o quadro) e o total é
/// rápido. Limites folgados para o modo debug e máquina ocupada: um passo
/// que o sistema tirou da CPU no meio passa de 50 ms sem ser lento, então
/// até 10% deles (no mínimo um) podem estourar.
#[test]
fn dez_mil_linhas_sem_travar() {
    let mut t = Term::new(120, 40, 50_000_000).unwrap();
    for i in 0..10_000 {
        t.feed(format!("{i:05} compiling crate_{} warning: unused\r\n", i % 97).as_bytes());
    }
    t.search_set("crate_42 ", SearchOptions::default()).unwrap();
    let started = Instant::now();
    let mut steps = Vec::new();
    loop {
        let step = Instant::now();
        let progress = t.search_step(16).unwrap();
        steps.push(step.elapsed());
        if progress == SearchProgress::Complete {
            break;
        }
    }
    let found = t.search_matches().unwrap();
    assert_eq!(found.len(), 103);
    let slow = steps
        .iter()
        .filter(|d| **d >= Duration::from_millis(50))
        .count();
    assert!(
        slow * 10 <= steps.len().max(10),
        "{slow} de {} passos passaram de 50 ms: {steps:?}",
        steps.len()
    );
    assert!(started.elapsed() < Duration::from_secs(2));
}

//! Micro benchmarks do motor (sem dependência extra). Ignorados no
//! `cargo test` normal; rode com:
//!
//! `cargo test -p exodus-term --release --test bench -- --ignored --nocapture`

#![allow(clippy::unwrap_used, clippy::print_stderr, missing_docs)]

use std::hint::black_box;
use std::time::Instant;

use exodus_term::{SearchOptions, SearchProgress, Term};

/// ~`size` bytes de saída colorida típica (SGR 256/truecolor + texto + CRLF).
fn colored_output(size: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(size + 256);
    let mut i: u32 = 0;
    while out.len() < size {
        let line = format!(
            "\x1b[38;5;{}m{:06} \x1b[1;38;2;{};{};{}mcompiling\x1b[0m crate_{} \
             \x1b[4mv0.{}.{}\x1b[0m src/lib.rs:{}:{} warning: unused variable `x_{}`\r\n",
            i % 256,
            i,
            i % 200,
            (i * 7) % 256,
            (i * 13) % 256,
            i % 97,
            i % 10,
            i % 31,
            i % 400,
            i % 80,
            i
        );
        out.extend_from_slice(line.as_bytes());
        i += 1;
    }
    out
}

#[test]
#[ignore = "benchmark: rode com --release --ignored"]
fn vazao_do_feed_50_mb() {
    let data = colored_output(50 * 1024 * 1024);
    let mut term = Term::new(300, 80, 10_000_000).unwrap();
    let start = Instant::now();
    for chunk in data.chunks(64 * 1024) {
        term.feed(chunk);
    }
    let secs = start.elapsed().as_secs_f64();
    let mb = data.len() as f64 / (1024.0 * 1024.0);
    eprintln!("feed: {mb:.0} MB em {secs:.3} s = {:.0} MB/s", mb / secs);
    black_box(term.frame().unwrap());
}

/// Tela cheia 300x80 colorida, repintada do zero (todas as linhas sujas).
fn full_screen(seed: u32) -> Vec<u8> {
    let mut out = b"\x1b[H".to_vec();
    for row in 0..80u32 {
        out.extend_from_slice(format!("\x1b[{};1H", row + 1).as_bytes());
        for col in 0..30u32 {
            let c = (seed + row + col) % 256;
            out.extend_from_slice(
                format!("\x1b[38;5;{c}m\x1b[48;5;{}mabcdefghi ", 255 - c).as_bytes(),
            );
        }
    }
    out
}

#[test]
#[ignore = "benchmark: rode com --release --ignored"]
fn leitura_da_grade_300x80() {
    let mut term = Term::new(300, 80, 1_000_000).unwrap();
    let screens: Vec<Vec<u8>> = (0..2).map(full_screen).collect();
    let rounds = 200u32;
    let mut full = 0.0;
    let mut idle = 0.0;
    for i in 0..rounds {
        term.feed(&screens[(i % 2) as usize]);
        let start = Instant::now();
        let frame = term.frame().unwrap();
        full += start.elapsed().as_secs_f64();
        assert_eq!(frame.dirty_rows().len(), 80);
        let start = Instant::now();
        let frame = term.frame().unwrap();
        idle += start.elapsed().as_secs_f64();
        assert!(frame.dirty_rows().is_empty());
    }
    let per = |t: f64| t * 1000.0 / f64::from(rounds);
    eprintln!(
        "grade 300x80: leitura cheia {:.3} ms/quadro, sem mudança {:.4} ms/quadro",
        per(full),
        per(idle)
    );
}

/// Busca num histórico de ~10 mil linhas (o que cabe em 10 MB de saída
/// colorida): pior passo por orçamento, tempo até completar e custo de ler
/// as ocorrências (com e sem maiúsculas exatas).
#[test]
#[ignore = "benchmark: rode com --release --ignored"]
fn busca_em_10_mil_linhas() {
    let data = colored_output(2 * 1024 * 1024);
    let mut term = Term::new(200, 50, 50_000_000).unwrap();
    term.feed(&data);
    let lines = term.scrollbar().unwrap().total;
    let cases = [
        ("crate_42 ", false, 4),
        ("warning", false, 4),
        ("Warning", true, 4),
        ("warning", false, 32),
    ];
    for (needle, case_sensitive, budget) in cases {
        let options = SearchOptions { case_sensitive };
        term.search_clear();
        term.search_set(needle, options).unwrap();
        let (start, mut worst, mut steps) = (Instant::now(), 0.0_f64, 0u32);
        loop {
            let step = Instant::now();
            let done = term.search_step(budget).unwrap() == SearchProgress::Complete;
            worst = worst.max(step.elapsed().as_secs_f64());
            steps += 1;
            if done {
                break;
            }
        }
        let total = start.elapsed().as_secs_f64();
        let read = Instant::now();
        let found = term.search_matches().unwrap();
        let read = read.elapsed().as_secs_f64();
        eprintln!(
            "busca {needle:?} (diferencia caixa: {case_sensitive}, orçamento {budget}) em {lines} linhas: {} achadas, \
             {steps} passos, pior passo {:.2} ms, total {:.1} ms, ler {:.2} ms",
            found.len(),
            worst * 1000.0,
            total * 1000.0,
            read * 1000.0
        );
    }
}

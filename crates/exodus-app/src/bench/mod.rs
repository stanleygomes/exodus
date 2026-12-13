//! Benchmarks do M4 (`make bench`): o app roda cenários sobre si mesmo, num
//! server isolado, e escreve as linhas da tabela no stdout.
//!
//! Ligado por `EXODUS_BENCH=full|open` (nunca no uso normal):
//! - `full`: grade ultrawide, tecla → quadro, quadros (normal, `seq`, pior
//!   caso de cores), CPU parado e RAM com 20 terminais; sai no fim.
//! - `open`: só o instante do primeiro quadro com o terminal no ar
//!   (`OPEN_EPOCH_NS <n>`); o script mede o tempo desde o `exec`.
//!
//! `EXODUS_BENCH_DIR` = pasta `bench/` (tem `colors.awk`),
//! `EXODUS_BENCH_TMP` = pasta de rascunho; `EXODUS_BENCH_COLS`/`_ROWS`
//! mudam a grade alvo (padrão 300x80, o ultrawide de 3440 px).

mod driver;
mod proc;
mod ram;
mod report;
mod scenarios;

use std::path::PathBuf;

use gpui::{AnyWindowHandle, App, Entity};

use crate::terminal_view::TerminalView;
use driver::Driver;

/// Qual bateria rodar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Tudo.
    Full,
    /// Só a abertura.
    Open,
}

/// Parâmetros lidos do ambiente.
#[derive(Debug, Clone)]
pub struct Config {
    /// Bateria.
    pub mode: Mode,
    /// Pasta com `colors.awk`.
    pub dir: PathBuf,
    /// Rascunho (arquivo de quadros coloridos).
    pub tmp: PathBuf,
    /// Colunas alvo.
    pub cols: u16,
    /// Linhas alvo.
    pub rows: u16,
}

impl Config {
    /// `None` fora do modo benchmark.
    #[must_use]
    pub fn from_env() -> Option<Self> {
        let mode = match std::env::var("EXODUS_BENCH").ok()?.as_str() {
            "full" => Mode::Full,
            "open" => Mode::Open,
            _ => return None,
        };
        let path = |k: &str, d: &str| PathBuf::from(std::env::var(k).unwrap_or_else(|_| d.into()));
        let num = |k: &str, d: u16| {
            std::env::var(k)
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(d)
        };
        Some(Self {
            mode,
            dir: path("EXODUS_BENCH_DIR", "bench"),
            tmp: path("EXODUS_BENCH_TMP", "/tmp"),
            cols: num("EXODUS_BENCH_COLS", 300),
            rows: num("EXODUS_BENCH_ROWS", 80),
        })
    }
}

/// Tamanho pedido à janela no benchmark: maior que a tela, o compositor
/// limita à tela (a grade alvo vem do tamanho da fonte, ver `font_size`).
#[must_use]
pub fn window_size() -> gpui::Size<gpui::Pixels> {
    gpui::size(gpui::px(4000.0), gpui::px(2000.0))
}

/// Fonte do benchmark. A tela de teste é 1920x1080; para caber 300x80
/// células (o ultrawide de 3440 px) a fonte encolhe. O custo do quadro
/// depende do número de células, não do tamanho do glifo.
#[must_use]
pub fn font_size() -> Option<f32> {
    std::env::var("EXODUS_BENCH_FONT").ok()?.parse().ok()
}

/// Liga a coleta e dispara a bateria. Sai do app quando termina.
pub fn start(cfg: Config, view: &Entity<TerminalView>, window: AnyWindowHandle, cx: &mut App) {
    view.update(cx, |v, _| v.probe_mut().enable());
    let weak = view.downgrade();
    cx.spawn(async move |cx| {
        let mut driver = Driver::new(weak, window, cfg, cx);
        scenarios::run(&mut driver).await;
        driver.quit();
    })
    .detach();
}

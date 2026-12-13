//! Os cenários, na ordem em que rodam.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use exodus_proto::KeyInput;

use super::driver::Driver;
use super::report::{Row, line, print, stats};
use super::{Mode, proc, ram};
use crate::app::tabs::MAX_LIVE_TERMINALS;

const LIVE_LIMIT: Duration = Duration::from_secs(20);
const CMD_LIMIT: Duration = Duration::from_secs(90);
/// Teclas do cenário tecla → quadro e intervalo entre elas.
const KEYS: usize = 100;
const KEY_GAP_MS: u64 = 25;
/// Janela de medida do CPU parado.
const IDLE_SECS: u64 = 10;
/// Quadros distintos do pior caso.
const COLOR_FRAMES: u32 = 20;
/// Meta de RAM com 20 abas (PLAN §6).
const RAM_GOAL: &str = "≤ 300 MB";
const RAM_LIMIT_MB: f64 = 300.0;

/// Roda a bateria escolhida.
pub async fn run(d: &mut Driver<'_>) {
    if !d.wait(LIVE_LIMIT, |v| v.is_live()).await {
        line("ERRO: o terminal não ficou no ar");
        return;
    }
    if d.cfg.mode == Mode::Open {
        d.wait(LIVE_LIMIT, |v| v.probe_mut().first_live().is_some())
            .await;
        let at = d.with(|v, _| v.probe_mut().first_live()).flatten();
        let ns = at
            .and_then(|t: SystemTime| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |t| t.as_nanos());
        line(&format!("OPEN_EPOCH_NS {ns}"));
        return;
    }
    let mut rows = Vec::new();
    let grid = fit_window(d).await;
    rows.push(Row::plain(
        "Grade medida",
        &format!("{}x{} células", grid.0, grid.1),
        "~300x80 (ultrawide)",
        None,
    ));
    d.run("true", CMD_LIMIT).await;
    rows.extend(typing(d).await);
    rows.extend(seq(d).await);
    rows.extend(worst_case(d, grid).await);
    rows.extend(idle(d).await);
    rows.extend(memory(d, grid));
    print(&rows);
}

/// Redimensiona a janela até a grade alvo; devolve a grade que coube.
async fn fit_window(d: &mut Driver<'_>) -> (u16, u16) {
    let current = d.with(|v, _| v.grid_and_cell()).flatten();
    let (cols, rows) = (d.cfg.cols, d.cfg.rows);
    if let Some(((c, r), cell)) = current
        && let Some(view) = d.with_window(|w| w.viewport_size())
    {
        let extra_w = f32::from(view.width) - f32::from(c) * cell.width;
        let extra_h = f32::from(view.height) - f32::from(r) * cell.height;
        let target = gpui::size(
            gpui::px(f32::from(cols) * cell.width + extra_w),
            gpui::px(f32::from(rows) * cell.height + extra_h),
        );
        d.with_window(|w| w.resize(target));
        d.wait(Duration::from_secs(3), move |v| {
            v.grid_and_cell().is_some_and(|(g, _)| g == (cols, rows))
        })
        .await;
    }
    // Deixa o pedido de resize ao server assentar (debounce de 60 ms).
    d.sleep(600).await;
    d.with(|v, _| v.term_size()).flatten().unwrap_or((0, 0))
}

/// Tecla → quadro e o quadro "normal" (um eco por vez).
async fn typing(d: &mut Driver<'_>) -> Vec<Row> {
    d.reset_samples();
    for _ in 0..KEYS {
        d.press(&KeyInput::press("key_x", "x"));
        d.sleep(KEY_GAP_MS).await;
    }
    d.sleep(200).await;
    let s = d.samples();
    d.press(&KeyInput::press("enter", "\r"));
    d.sleep(300).await;
    vec![
        Row::timing(
            "Tecla → eco aplicado (sem pintar)",
            stats(s.key_applied),
            "≤ 3 ms p99",
            3.0,
        ),
        Row::timing(
            "Tecla → quadro com o eco pintado",
            stats(s.key_painted),
            "≤ 20 ms p99 (1 vblank de 60 Hz + 3 ms)",
            20.0,
        ),
        Row::timing(
            "Quadro normal (digitando)",
            stats(s.paint),
            "≤ 4 ms p99",
            4.0,
        ),
    ]
}

async fn seq(d: &mut Driver<'_>) -> Vec<Row> {
    d.reset_samples();
    let done = d.run("seq 1 200000", CMD_LIMIT).await;
    let s = d.samples();
    let name = if done {
        "Quadro com `seq 1 200000`"
    } else {
        "Quadro com `seq 1 200000` (estourou o tempo)"
    };
    vec![
        Row::timing(name, stats(s.paint), "≤ 4 ms p99", 4.0),
        shape_row("  └ só moldar as linhas (prepaint)", s.shape),
    ]
}

/// Linha extra: quanto do quadro é moldar (prepaint).
fn shape_row(name: &str, shape: Vec<Duration>) -> Row {
    let mut row = Row::timing(name, stats(shape), "sem meta", f64::INFINITY);
    row.ok = None;
    row
}

async fn worst_case(d: &mut Driver<'_>, grid: (u16, u16)) -> Vec<Row> {
    let awk = d.cfg.dir.join("colors.awk");
    let out = d.cfg.tmp.join("colors.out");
    let gen_cmd = format!(
        "awk -f {} -v cols={} -v rows={} -v frames={COLOR_FRAMES} > {}",
        awk.display(),
        grid.0,
        grid.1,
        out.display()
    );
    d.run(&gen_cmd, CMD_LIMIT).await;
    d.reset_samples();
    let done = d.run(&format!("cat {}", out.display()), CMD_LIMIT).await;
    let s = d.samples();
    let _ = std::fs::remove_file(&out);
    let name = if done {
        "Quadro pior caso (cor por célula)"
    } else {
        "Quadro pior caso (estourou o tempo)"
    };
    vec![
        // O GPUI pinta um retângulo por trecho de fundo e um glifo por
        // trecho de cor: com cor por célula são ~23 mil primitivas.
        Row::timing(name, stats(s.paint), "≤ 25 ms p99 (limite do GPUI)", 25.0),
        Row::timing(
            "  └ só moldar as linhas (prepaint, nosso)",
            stats(s.shape),
            "≤ 4 ms p99",
            4.0,
        ),
    ]
}

async fn idle(d: &mut Driver<'_>) -> Vec<Row> {
    d.sleep(1500).await;
    let paints0 = d.with(|v, _| v.probe_mut().paints()).unwrap_or(0);
    let ticks0 = proc::cpu_ticks();
    d.sleep(IDLE_SECS * 1000).await;
    let paints1 = d.with(|v, _| v.probe_mut().paints()).unwrap_or(0);
    let ticks = proc::cpu_ticks()
        .zip(ticks0)
        .map_or(u64::MAX, |(a, b)| a - b);
    let paints = paints1 - paints0;
    vec![Row::plain(
        "CPU parado (pisca do cursor desligado)",
        &format!("{ticks} ticks (10 ms) em {IDLE_SECS} s; {paints} quadros"),
        "~0 (sem redesenho)",
        Some(ticks <= 1 && paints == 0),
    )]
}

fn memory(d: &mut Driver<'_>, grid: (u16, u16)) -> Vec<Row> {
    let Some(r) = d.with(|_, _| ram::measure(grid.0, grid.1)).flatten() else {
        return vec![Row::plain(
            "RAM com 20 abas",
            "falhou",
            RAM_GOAL,
            Some(false),
        )];
    };
    let live = MAX_LIVE_TERMINALS.min(ram::TABS);
    let each = (r.after - r.before) / ram::TABS as f64;
    vec![
        Row::plain(
            &format!(
                "RAM com {} abas, {live} terminais vivos (como o app)",
                ram::TABS
            ),
            &format!("{:.0} MB total ({:.0} MB base)", r.app, r.before),
            RAM_GOAL,
            Some(r.app <= RAM_LIMIT_MB),
        ),
        Row::plain(
            &format!("  └ pior caso: {} terminais vivos", ram::TABS),
            &format!("{:.0} MB total ({each:.1} MB cada)", r.after),
            "sem meta",
            None,
        ),
    ]
}

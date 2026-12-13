//! `EXODUS_TOUR=1` (só para medir): visita todas as abas em ordem, uma a
//! cada 300 ms, e põe no log a RAM (RSS) e quantas vistas ficaram vivas.
//! Serve para checar o limite de vistas com muitas abas.
//!
//! `EXODUS_TOUR=shots`: roteiro de prints (`tour_shots.rs`).
//!
//! `EXODUS_TOUR=panel`: abre e fecha o painel direito [`PANEL_TOGGLES`]
//! vezes e põe no log a grade do terminal a cada passo (com
//! `EXODUS_TRACE_FRAMES=1`, o tempo dos quadros sai junto).

use std::time::Duration;

use gpui::{Context, Window};

use super::Root;

/// Intervalo entre visitas.
const STEP: Duration = Duration::from_millis(300);
/// Vezes que o passeio do painel abre/fecha.
const PANEL_TOGGLES: usize = 10;
/// Intervalo entre abrir e fechar (passa do debounce do resize).
const PANEL_STEP: Duration = Duration::from_millis(700);

/// RSS do processo em MB (`/proc/self/statm`, páginas de 4 KB).
fn rss_mb() -> Option<u64> {
    let statm = std::fs::read_to_string("/proc/self/statm").ok()?;
    let pages: u64 = statm.split_whitespace().nth(1)?.parse().ok()?;
    Some(pages * 4 / 1024)
}

impl Root {
    /// Começa o passeio se `EXODUS_TOUR=1` (espera as abas carregarem).
    pub(super) fn maybe_tour(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.toured {
            return;
        }
        self.toured = true;
        if std::env::var("EXODUS_TOUR").is_ok_and(|v| v == "panel") {
            return self.panel_tour(window, cx);
        }
        if std::env::var("EXODUS_TOUR").is_ok_and(|v| v == "shots") {
            return self.shots_tour(window, cx);
        }
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            let mut i = 0;
            loop {
                let more = this.update_in(cx, |r, window, cx| {
                    let tabs = r.all_display_tabs();
                    let key = tabs.get(i).cloned();
                    if let Some(key) = &key {
                        r.activate(key, window, cx);
                    }
                    let (live, total) = (r.views.len(), tabs.len());
                    tracing::info!(i, total, live, rss_mb = rss_mb(), "passeio");
                    key.is_some()
                });
                if !matches!(more, Ok(true)) {
                    return;
                }
                i += 1;
                cx.background_executor().timer(STEP).await;
            }
        })
        .detach();
    }

    fn panel_tour(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            for i in 0..=PANEL_TOGGLES {
                let done = this.update_in(cx, |r, window, cx| {
                    let view = r.active_view();
                    let grid = view
                        .as_ref()
                        .and_then(|v| v.terminal())
                        .and_then(|t| t.read(cx).grid_and_cell())
                        .map(|(g, _)| g);
                    tracing::info!(i, open = r.panel.open, ?grid, "passeio do painel");
                    if i < PANEL_TOGGLES {
                        r.toggle_panel(window, cx);
                    }
                });
                if done.is_err() {
                    return;
                }
                cx.background_executor().timer(PANEL_STEP).await;
            }
        })
        .detach();
    }

    /// Todas as abas na ordem da tela.
    pub(super) fn all_display_tabs(&self) -> Vec<crate::workspace::TabKey> {
        let mut out = Vec::new();
        for host in &self.ws.hosts {
            for i in crate::workspace::order::session_order(host, &self.prefs) {
                out.extend(self.session_tabs(&host.id, &host.sessions[i].id));
            }
        }
        out
    }
}

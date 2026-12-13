//! `EXODUS_TOUR=1` (só para medir): visita todas as abas em ordem, uma a
//! cada 300 ms, e põe no log a RAM (RSS) e quantas vistas ficaram vivas.
//! Serve para checar o limite de vistas com muitas abas.

use std::time::Duration;

use gpui::{Context, Window};

use super::Root;

/// Intervalo entre visitas.
const STEP: Duration = Duration::from_millis(300);

/// RSS do processo em MB (`/proc/self/statm`, páginas de 4 KB).
fn rss_mb() -> Option<u64> {
    let statm = std::fs::read_to_string("/proc/self/statm").ok()?;
    let pages: u64 = statm.split_whitespace().nth(1)?.parse().ok()?;
    Some(pages * 4 / 1024)
}

impl Root {
    /// Começa o passeio se `EXODUS_TOUR=1` (espera as abas carregarem).
    pub(super) fn maybe_tour(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.toured || std::env::var("EXODUS_TOUR").map_or(true, |v| v != "1") {
            return;
        }
        self.toured = true;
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

    /// Todas as abas na ordem da tela.
    fn all_display_tabs(&self) -> Vec<crate::workspace::TabKey> {
        let mut out = Vec::new();
        for host in &self.ws.hosts {
            for i in crate::workspace::order::session_order(host, &self.prefs) {
                out.extend(self.session_tabs(&host.id, &host.sessions[i].id));
            }
        }
        out
    }
}

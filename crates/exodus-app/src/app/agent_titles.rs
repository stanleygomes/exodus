//! Título da conversa do Antigravity como nome da aba (dono, 2026-12-14;
//! como no Orca). O `agy` não põe título no terminal: guarda num SQLite
//! dele (`exodus_core::agent_title`). Sem polling: lê quando muda o
//! conjunto de painéis com `agy` (processo novo, aba nova) e quando o
//! `notify` avisa que a pasta dele mudou (conversa nova, título novo).
//! Só o host local: o arquivo de um host remoto fica na outra máquina.

use std::path::{Path, PathBuf};
use std::time::Duration;

use exodus_core::agent_title::{antigravity_dir, antigravity_title};
use exodus_proto::BlockId;
use gpui::{AppContext, Context, Task};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};

use super::{LOCAL_HOST, Root};

/// Espera depois de um aviso do `notify` (o agy grava em rajadas).
const SETTLE: Duration = Duration::from_millis(400);

/// O vigia e o último conjunto de painéis lido.
#[derive(Default)]
pub(super) struct AgentTitles {
    started: bool,
    _watch: Option<(RecommendedWatcher, Task<()>)>,
    seen: Vec<(BlockId, u32)>,
}

/// Arquivos que mudam quando uma conversa nasce ou ganha título.
fn relevant(path: &Path) -> bool {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    name.starts_with("conversation_summaries.db") || name.ends_with(".lock")
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

impl Root {
    /// Depois de mudar o modelo: liga o vigia (uma vez) e relê se o
    /// conjunto de painéis com `agy` mudou.
    pub(super) fn sync_agent_titles(&mut self, cx: &mut Context<Self>) {
        if !self.agent_titles.started {
            self.agent_titles.started = true;
            self.agent_titles._watch = self.watch_antigravity(cx);
        }
        let now = self.ws.antigravity_panes(LOCAL_HOST);
        if now != self.agent_titles.seen {
            self.agent_titles.seen.clone_from(&now);
            self.read_agent_titles(now, cx);
        }
    }

    fn watch_antigravity(&self, cx: &mut Context<Self>) -> Option<(RecommendedWatcher, Task<()>)> {
        let dir = antigravity_dir(&home()?);
        let (tx, rx) = async_channel::bounded::<()>(1);
        let mut watcher = notify::recommended_watcher(move |e: notify::Result<notify::Event>| {
            let hit = e.is_ok_and(|e| !e.kind.is_access() && e.paths.iter().any(|p| relevant(p)));
            if hit {
                let _ = tx.try_send(());
            }
        })
        .ok()?;
        watcher.watch(&dir, RecursiveMode::NonRecursive).ok()?;
        let presence = dir.join("presence");
        if presence.is_dir() {
            let _ = watcher.watch(&presence, RecursiveMode::NonRecursive);
        }
        let task = cx.spawn(async move |this, cx| {
            while rx.recv().await.is_ok() {
                cx.background_executor().timer(SETTLE).await;
                let ok = this.update(cx, |r, cx| {
                    let panes = r.agent_titles.seen.clone();
                    r.read_agent_titles(panes, cx);
                });
                if ok.is_err() {
                    break;
                }
            }
        });
        Some((watcher, task))
    }

    /// Lê os títulos fora da thread da UI e põe nas abas.
    fn read_agent_titles(&self, panes: Vec<(BlockId, u32)>, cx: &mut Context<Self>) {
        let Some(home) = home() else {
            return;
        };
        let read = cx.background_spawn(async move {
            panes
                .into_iter()
                .filter_map(|(block, pid)| Some((block, antigravity_title(&home, pid)?)))
                .collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            let titles = read.await;
            let _ = this.update(cx, |r, cx| {
                if r.ws.set_agent_titles(LOCAL_HOST, &titles) {
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

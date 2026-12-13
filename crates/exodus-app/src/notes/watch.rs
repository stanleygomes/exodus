//! Aviso de mudança na pasta das notas (`notify`, por evento, sem
//! polling). Só diz "algo mudou"; quem recebe relê a lista e confere a
//! nota aberta (o eco do próprio autosave é ignorado pela sessão).

use std::path::Path;

use notify::{RecommendedWatcher, RecursiveMode, Watcher};

/// Vigia `dir` (sem subpastas: a `.trash/` não interessa). O canal recebe
/// um `()` por lote de eventos; o vigia para quando o `RecommendedWatcher`
/// sai de escopo.
pub fn watch(dir: &Path) -> notify::Result<(RecommendedWatcher, async_channel::Receiver<()>)> {
    let (tx, rx) = async_channel::bounded(1);
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let relevant = event.is_ok_and(|e| !e.kind.is_access());
        if relevant {
            // Canal cheio = já há um aviso pendente; basta um.
            let _ = tx.try_send(());
        }
    })?;
    watcher.watch(dir, RecursiveMode::NonRecursive)?;
    Ok((watcher, rx))
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    #[test]
    fn escrita_de_fora_avisa() {
        let dir = tempfile::tempdir().unwrap();
        let (_w, rx) = watch(dir.path()).unwrap();
        std::fs::write(dir.path().join("a.md"), "# A\n").unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while rx.try_recv().is_err() {
            assert!(Instant::now() < deadline, "nenhum aviso do notify");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

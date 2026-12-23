//! Aviso de mudança numa pasta (`notify`, por evento, sem polling): a das
//! notas e a dos temas. Manda os caminhos que mudaram: as notas conferem
//! a nota aberta e só releem a lista (no fundo) se mudou outra; os temas
//! releem o catálogo.

use std::path::{Path, PathBuf};

use notify::{RecommendedWatcher, RecursiveMode, Watcher};

/// Vigia `dir` (sem subpastas: a `.trash/` das notas não interessa). O canal recebe
/// os caminhos de cada evento (vazio = erro do vigia: releia tudo); o
/// vigia para quando o `RecommendedWatcher` sai de escopo.
pub fn watch(
    dir: &Path,
) -> notify::Result<(RecommendedWatcher, async_channel::Receiver<Vec<PathBuf>>)> {
    let (tx, rx) = async_channel::unbounded();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let paths = match event {
            Ok(e) if e.kind.is_access() => return,
            Ok(e) => e.paths,
            Err(_) => Vec::new(),
        };
        // O receptor some junto com a vista.
        let _ = tx.try_send(paths);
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
        let paths = loop {
            if let Ok(paths) = rx.try_recv() {
                break paths;
            }
            assert!(Instant::now() < deadline, "nenhum aviso do notify");
            std::thread::sleep(Duration::from_millis(20));
        };
        assert!(paths.iter().any(|p| p.ends_with("a.md")), "{paths:?}");
    }
}

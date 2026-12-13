//! Aviso de mudança no repositório sem polling (`notify`/inotify): vigia
//! só a pasta do git (sem subpastas) e a `logs/`, e só liga para o
//! `index`, o `HEAD` (troca de branch; em `logs/HEAD`, todo commit) e os
//! marcadores de merge/rebase. O arquivo de trabalho editado não acorda
//! nada: isso vem do terminal voltar ao prompt e do foco da janela.

use std::path::Path;

use notify::{RecommendedWatcher, RecursiveMode, Watcher};

/// Nomes que interessam (o `.lock` renomeado chega com o nome final).
const NAMES: &[&str] = &[
    "index",
    "HEAD",
    "MERGE_HEAD",
    "REBASE_HEAD",
    "CHERRY_PICK_HEAD",
];

/// O evento toca um arquivo que interessa?
#[must_use]
pub fn relevant(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| NAMES.contains(&n))
}

/// Vigia `git_dir`. O canal recebe um `()` por lote; o vigia para quando
/// o `RecommendedWatcher` sai de escopo.
pub fn watch(git_dir: &Path) -> notify::Result<(RecommendedWatcher, async_channel::Receiver<()>)> {
    let (tx, rx) = async_channel::bounded(1);
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let hit = event.is_ok_and(|e| !e.kind.is_access() && e.paths.iter().any(|p| relevant(p)));
        if hit {
            // Canal cheio = já há um aviso pendente.
            let _ = tx.try_send(());
        }
    })?;
    watcher.watch(git_dir, RecursiveMode::NonRecursive)?;
    let logs = git_dir.join("logs");
    if logs.is_dir() {
        watcher.watch(&logs, RecursiveMode::NonRecursive)?;
    }
    Ok((watcher, rx))
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    #[test]
    fn index_avisa_e_objeto_nao() {
        assert!(relevant(Path::new("/r/.git/index")));
        assert!(relevant(Path::new("/r/.git/logs/HEAD")));
        assert!(!relevant(Path::new("/r/.git/index.lock")));
        assert!(!relevant(Path::new("/r/.git/FETCH_HEAD")));
        let dir = tempfile::tempdir().unwrap();
        let (_w, rx) = watch(dir.path()).unwrap();
        std::fs::write(dir.path().join("config"), "x").unwrap();
        std::fs::write(dir.path().join("index"), "x").unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while rx.try_recv().is_err() {
            assert!(Instant::now() < deadline, "nenhum aviso do notify");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

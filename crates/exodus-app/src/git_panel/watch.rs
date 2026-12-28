//! Aviso de mudança no repositório sem polling (`notify`/inotify). Na
//! pasta do git (sem subpastas) e na `logs/`, só o `index`, o `HEAD`
//! (troca de branch; em `logs/HEAD`, todo commit) e os marcadores de
//! merge/rebase. Na árvore de trabalho, cada pasta que o git não ignora
//! (`Repo::folders`, sem subpastas): um arquivo salvo por outro programa
//! aparece sozinho, e `target/`/`node_modules/` não gastam vigia. Pasta
//! nova pede outra lista.

use std::path::{Component, Path};

use gpui::{Context, Window};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};

use super::target::git_dir;
use super::view::{DEBOUNCE, GitView};

/// O que um lote de eventos pede.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wake {
    /// Reler o status.
    Changed,
    /// Reler o status e vigiar de novo (apareceu uma pasta).
    NewFolder,
}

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

/// O evento na árvore de trabalho conta? (Nada dentro de um `.git`.)
fn in_work_tree(path: &Path) -> bool {
    !path
        .components()
        .any(|c| c == Component::Normal(".git".as_ref()))
}

/// O que o evento pede (`None`: nada).
fn wake_of(event: &notify::Event, git_dir: &Path) -> Option<Wake> {
    if event.kind.is_access() {
        return None;
    }
    let mut wake = None;
    for p in &event.paths {
        if p.starts_with(git_dir) {
            if relevant(p) {
                wake = wake.or(Some(Wake::Changed));
            }
        } else if in_work_tree(p) {
            if event.kind.is_create() && p.is_dir() {
                return Some(Wake::NewFolder);
            }
            wake = Some(Wake::Changed);
        }
    }
    wake
}

/// Vigia `git_dir` e as `folders` (relativas a `work`). O canal recebe um
/// [`Wake`] por lote; o vigia para quando o `RecommendedWatcher` sai de
/// escopo. Pasta que não dá para vigiar fica de fora.
pub fn watch(
    git_dir: &Path,
    work: &Path,
    folders: &[String],
) -> notify::Result<(RecommendedWatcher, async_channel::Receiver<Wake>)> {
    let (tx, rx) = async_channel::bounded(8);
    let dir = git_dir.to_path_buf();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        if let Some(wake) = event.ok().and_then(|e| wake_of(&e, &dir)) {
            // Canal cheio = já há avisos pendentes.
            let _ = tx.try_send(wake);
        }
    })?;
    watcher.watch(git_dir, RecursiveMode::NonRecursive)?;
    let logs = git_dir.join("logs");
    if logs.is_dir() {
        watcher.watch(&logs, RecursiveMode::NonRecursive)?;
    }
    for f in folders {
        let d = work.join(f);
        if let Err(e) = watcher.watch(&d, RecursiveMode::NonRecursive) {
            tracing::debug!(error = %e, dir = %d.display(), "git: pasta não vigiada");
        }
    }
    Ok((watcher, rx))
}

impl GitView {
    /// Vigia o repositório aberto: lista as pastas no fundo, vigia e, a
    /// cada aviso, relê; pasta nova refaz a lista.
    pub(super) fn start_watch(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(repo) = self.repo.clone() else {
            return;
        };
        let work = repo.root().to_path_buf();
        let Some(dir) = git_dir(&work) else {
            return;
        };
        self.watch_task = Some(cx.spawn_in(window, async move |this, cx| {
            loop {
                let r = repo.clone();
                let listing = cx
                    .background_executor()
                    .spawn(async move { r.folders() })
                    .await;
                let folders = listing.unwrap_or_else(|e| {
                    tracing::debug!(error = %e, "git: sem lista de pastas");
                    Vec::new()
                });
                let (watcher, rx) = match watch(&dir, &work, &folders) {
                    Ok(pair) => pair,
                    Err(e) => {
                        tracing::debug!(error = %e, "git: sem vigia do .git");
                        return;
                    }
                };
                if this.update(cx, |v, _| v.watcher = Some(watcher)).is_err() {
                    return;
                }
                while let Ok(wake) = rx.recv().await {
                    let alive = this.update(cx, |v, cx| v.schedule_refresh(DEBOUNCE, cx));
                    if alive.is_err() {
                        return;
                    }
                    if wake == Wake::NewFolder {
                        break;
                    }
                }
            }
        }));
    }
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
        let (_w, rx) = watch(dir.path(), dir.path(), &[]).unwrap();
        std::fs::write(dir.path().join("config"), "x").unwrap();
        std::fs::write(dir.path().join("index"), "x").unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while rx.try_recv().is_err() {
            assert!(Instant::now() < deadline, "nenhum aviso do notify");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn arquivo_salvo_de_fora_avisa() {
        let work = tempfile::tempdir().unwrap();
        let git = work.path().join(".git");
        std::fs::create_dir_all(work.path().join("src")).unwrap();
        std::fs::create_dir_all(&git).unwrap();
        let (_w, rx) = watch(&git, work.path(), &["src".into()]).unwrap();
        std::fs::write(git.join("config"), "x").unwrap();
        std::fs::write(work.path().join("src/a.rs"), "x").unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Ok(w) = rx.try_recv() {
                assert_eq!(w, Wake::Changed);
                break;
            }
            assert!(Instant::now() < deadline, "nenhum aviso do notify");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!in_work_tree(Path::new("/r/.git/objects/ab")));
        assert!(in_work_tree(Path::new("/r/src/a.rs")));
    }
}

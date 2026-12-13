//! Live reload: reacts to filesystem events (inotify), never polls.
//!
//! Saves of the app write only the sections that changed, over the text
//! re-read from disk, so a hand edit of another section saved just before
//! survives. If that hand edit had not been reported yet, it still is
//! (the save does not swallow it). When `config.toml` is a symlink, the
//! folder of its target is watched too.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};

use super::write::{read_or_empty, resolve_link, write_atomic};
use super::{Config, ConfigError, Paths, Section, Warning, WarningKind};

/// The result of an external edit of `config.toml`.
#[derive(Debug, Clone, PartialEq)]
pub struct ConfigChange {
    /// The new effective config (the previous one when the file is broken).
    pub config: Config,
    /// Warnings of the new content.
    pub warnings: Vec<Warning>,
    /// Sections that differ from the previous config.
    pub changed: Vec<Section>,
}

struct State {
    /// Last text seen on disk, written by us or read after an event.
    text: String,
    config: Config,
}

/// Quiet time after the last event before the file is read.
const SETTLE: Duration = Duration::from_millis(60);

type Shared = Arc<Mutex<State>>;

/// Watches `config.toml` and sends a [`ConfigChange`] per external edit.
/// Writes done through [`ConfigWatcher::save`] are not reported back.
pub struct ConfigWatcher {
    // Held to keep the watch alive.
    _watcher: RecommendedWatcher,
    state: Shared,
    path: PathBuf,
}

impl ConfigWatcher {
    /// Start watching. `initial` is the config currently in use.
    pub fn start(
        paths: &Paths,
        initial: Config,
    ) -> Result<(Self, Receiver<ConfigChange>), ConfigError> {
        let path = paths.config_file();
        std::fs::create_dir_all(paths.config_dir()).map_err(|source| ConfigError::Io {
            path: path.clone(),
            source,
        })?;
        let text = read_or_empty(&path)?;
        let state = Arc::new(Mutex::new(State {
            text,
            config: initial,
        }));
        let (tx, rx) = mpsc::channel();
        let (wake, woken) = mpsc::channel();
        let (worker_state, worker_path) = (Arc::clone(&state), path.clone());
        std::thread::spawn(move || debounced_reload(&woken, &worker_state, &worker_path, &tx));
        let target = resolve_link(&path).unwrap_or_else(|_| path.clone());
        let handler = {
            let (path, target) = (path.clone(), target.clone());
            move |event: notify::Result<notify::Event>| on_event(&[&path, &target], &wake, event)
        };
        let mut watcher = notify::recommended_watcher(handler)?;
        // The parent directory: editors replace the file by renaming.
        watcher.watch(paths.config_dir(), RecursiveMode::NonRecursive)?;
        if let Some(dir) = target.parent().filter(|d| *d != paths.config_dir()) {
            watcher.watch(dir, RecursiveMode::NonRecursive)?;
        }
        Ok((
            Self {
                _watcher: watcher,
                state,
                path,
            },
            rx,
        ))
    }

    /// Save the `sections` of `config` that changed, over the file as it
    /// is on disk now, and remember the result so the filesystem event of
    /// this write is ignored. A hand edit not reported yet still is.
    pub fn save(&self, config: &Config, sections: &[Section]) -> Result<(), ConfigError> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let disk = read_or_empty(&self.path)?;
        let text = config.render_sections(&disk, sections)?;
        if text != disk {
            write_atomic(&self.path, &text)?;
        }
        // The disk had an edit not seen yet: leave the old text so the
        // reload after this write reports it (diffed against `config`).
        if disk == state.text {
            state.text = text;
        }
        state.config = config.clone();
        Ok(())
    }
}

fn on_event(paths: &[&PathBuf], wake: &Sender<()>, event: notify::Result<notify::Event>) {
    let Ok(event) = event else { return };
    let relevant = matches!(
        event.kind,
        EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)
    );
    if relevant && event.paths.iter().any(|p| paths.contains(&p)) {
        // A closed channel just means the watcher is shutting down.
        let _ = wake.send(());
    }
}

/// Wait for a burst of events to settle (a truncating write produces an
/// empty file first), then reload once. Ends when the watcher is dropped.
fn debounced_reload(woken: &Receiver<()>, state: &Shared, path: &Path, tx: &Sender<ConfigChange>) {
    while woken.recv().is_ok() {
        while woken.recv_timeout(SETTLE).is_ok() {}
        reload(state, path, tx);
    }
}

fn reload(state: &Shared, path: &Path, tx: &Sender<ConfigChange>) {
    let Ok(text) = read_or_empty(path) else {
        return;
    };
    let mut state = state.lock().unwrap_or_else(PoisonError::into_inner);
    if text == state.text {
        return;
    }
    let change = match Config::parse(&text) {
        Ok(loaded) => ConfigChange {
            changed: state.config.changed_sections(&loaded.config),
            config: loaded.config,
            warnings: loaded.warnings,
        },
        Err(e) => ConfigChange {
            config: state.config.clone(),
            warnings: vec![Warning {
                path: String::new(),
                kind: WarningKind::Syntax(e.to_string()),
            }],
            changed: Vec::new(),
        },
    };
    state.text = text;
    state.config = change.config.clone();
    // A dropped receiver just means nobody listens anymore.
    let _ = tx.send(change);
}

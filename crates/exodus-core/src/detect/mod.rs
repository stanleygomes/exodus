//! Tab icon detection.
//!
//! Priority (first match wins): AI agent, then language or tool running in
//! the foreground, then technology of the folder (rules ported from
//! Starship, see [`folder`]), then the generic `>_` terminal with the path.
//!
//! The detector is pure: the app feeds it the foreground process (as Rex's
//! `terminal.process` reports it), the last `program_status` app and a
//! [`DirLister`] (backed by `terminal.list_dir`, so it works on remote hosts
//! too). Folder results are cached per `(host, cwd)`.

mod folder;
mod icons;
mod process;

use std::collections::HashMap;

pub use folder::DirItem;
pub use icons::{all_ids, color_of};
pub use process::is_shell;

/// O ícone do agente chamado `name` (`claude`, `/usr/bin/codex`...).
#[must_use]
pub fn agent_icon_for_name(name: &str) -> Option<&'static str> {
    process::agent_for_app(name).map(|d| d.icon)
}

/// O ícone do agente que roda em `p` (`agent.claude`...), se for um.
#[must_use]
pub fn agent_icon(p: &ForegroundProcess) -> Option<&'static str> {
    process::agent_for_process(p).map(|d| d.icon)
}

/// Lists the entries of a folder (the app implements it with `list_dir`).
pub trait DirLister {
    /// Entries of `path`, or `None` when it cannot be listed.
    fn list(&self, path: &str) -> Option<Vec<DirItem>>;
}

/// Foreground process of a terminal.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ForegroundProcess {
    /// Executable name (Linux may cut it to 15 bytes).
    pub name: String,
    /// First argument as the process shows it.
    pub argv0: Option<String>,
    /// Script run by an interpreter (node, python...).
    pub script: Option<String>,
    /// Full argument list, program name first.
    pub argv: Vec<String>,
    /// Working directory.
    pub cwd: Option<String>,
    /// Process ID on the host that runs it (to read its open files, as
    /// [`crate::agent_title`] does on this machine).
    pub pid: Option<u32>,
}

/// Everything the detector looks at for one tab.
#[derive(Debug, Clone, Default)]
pub struct DetectInput {
    /// Host id; part of the folder cache key.
    pub host: String,
    /// Foreground process, if known.
    pub process: Option<ForegroundProcess>,
    /// `app` of the last `program_status` record, if any.
    pub app: Option<String>,
    /// Shell working directory (from `pwd_changed`); falls back to the
    /// process `cwd`.
    pub cwd: Option<String>,
    /// Home of the user on that host, for the `~` in the path.
    pub home: Option<String>,
}

/// Which rule produced the icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// An AI agent.
    Agent,
    /// A language or tool running now.
    Runtime,
    /// Technology of the current folder.
    Folder,
    /// Nothing special: generic terminal.
    Terminal,
}

/// Result of the detection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detection {
    /// Stable icon id (`agent.claude`, `lang.rust`, `terminal`...).
    pub icon: &'static str,
    /// Brand color of the icon, `0xRRGGBB`.
    pub color: u32,
    /// Row name: agent name, running process or shell.
    pub title: String,
    /// Short path (`~` instead of home), empty when unknown.
    pub path: String,
    /// Rule that matched.
    pub source: Source,
}

/// Detector with a per-folder cache.
#[derive(Debug, Default)]
pub struct Detector {
    cache: HashMap<(String, String), Option<&'static str>>,
}

impl Detector {
    /// New detector with an empty cache.
    pub fn new() -> Self {
        Self::default()
    }

    /// Forgets the cached result of a folder (after a `pwd_changed` away,
    /// or when the user asks for a refresh).
    pub fn invalidate(&mut self, host: &str, cwd: &str) {
        self.cache.remove(&(host.to_owned(), cwd.to_owned()));
    }

    /// Drops the whole cache.
    pub fn clear(&mut self) {
        self.cache.clear();
    }

    /// Number of cached folders.
    pub fn cached(&self) -> usize {
        self.cache.len()
    }

    /// Picks the icon for a tab.
    pub fn detect(&mut self, input: &DetectInput, lister: &dyn DirLister) -> Detection {
        let cwd = input
            .cwd
            .as_deref()
            .or(input.process.as_ref().and_then(|p| p.cwd.as_deref()));
        let path = cwd
            .map(|c| short_path(c, input.home.as_deref()))
            .unwrap_or_default();
        let proc = input.process.as_ref();
        let shell_title = || proc.map_or_else(|| "terminal".to_owned(), |p| p.name.clone());
        let make = |icon: &'static str, title: String, source| Detection {
            icon,
            color: color_of(icon).unwrap_or(icons::TERMINAL_COLOR),
            title,
            path: path.clone(),
            source,
        };

        let agent = proc
            .and_then(process::agent_for_process)
            .or_else(|| input.app.as_deref().and_then(process::agent_for_app));
        if let Some(def) = agent {
            return make(def.icon, def.title.to_owned(), Source::Agent);
        }
        if let Some(p) = proc
            && let Some(icon) = process::runtime_for_process(p)
        {
            return make(icon, p.name.clone(), Source::Runtime);
        }
        if let Some(icon) = cwd.and_then(|c| self.folder_icon(&input.host, c, lister)) {
            return make(icon, shell_title(), Source::Folder);
        }
        make(icons::TERMINAL, shell_title(), Source::Terminal)
    }

    fn folder_icon(
        &mut self,
        host: &str,
        cwd: &str,
        lister: &dyn DirLister,
    ) -> Option<&'static str> {
        let key = (host.to_owned(), cwd.to_owned());
        if let Some(hit) = self.cache.get(&key) {
            return *hit;
        }
        // A folder that cannot be listed is not cached: try again next time.
        let items = lister.list(cwd)?;
        let icon = folder::match_folder(&items);
        self.cache.insert(key, icon);
        icon
    }
}

/// `cwd` with the home prefix replaced by `~`.
pub fn short_path(cwd: &str, home: Option<&str>) -> String {
    let Some(home) = home
        .map(|h| h.trim_end_matches('/'))
        .filter(|h| !h.is_empty())
    else {
        return cwd.to_owned();
    };
    match cwd.strip_prefix(home) {
        Some("") => "~".to_owned(),
        Some(rest) if rest.starts_with('/') => format!("~{rest}"),
        _ => cwd.to_owned(),
    }
}

#[cfg(test)]
mod tests;

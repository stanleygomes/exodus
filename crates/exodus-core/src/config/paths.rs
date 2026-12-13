//! XDG locations of everything Exodus keeps on disk.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::ConfigError;

const APP_DIR: &str = "exodus";

/// Resolved directories. Build one with [`Paths::from_env`] in the app and
/// with [`Paths::with_roots`] in tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    config: PathBuf,
    state: PathBuf,
    cache: PathBuf,
}

impl Paths {
    /// Resolve from the environment (`XDG_CONFIG_HOME`, `XDG_STATE_HOME`,
    /// `XDG_CACHE_HOME`, falling back to `~/.config`, `~/.local/state` and
    /// `~/.cache`).
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::resolve(|name| std::env::var_os(name))
    }

    /// Like [`Paths::from_env`] with an injected environment lookup.
    pub fn resolve(env: impl Fn(&str) -> Option<OsString>) -> Result<Self, ConfigError> {
        // The XDG spec: a relative value must be ignored.
        let absolute = |name: &str| env(name).map(PathBuf::from).filter(|p| p.is_absolute());
        let home = absolute("HOME");
        let base = |var: &str, fallback: &str| -> Result<PathBuf, ConfigError> {
            match (absolute(var), &home) {
                (Some(dir), _) => Ok(dir),
                (None, Some(home)) => Ok(home.join(fallback)),
                (None, None) => Err(ConfigError::NoHome),
            }
        };
        Ok(Self::with_roots(
            &base("XDG_CONFIG_HOME", ".config")?,
            &base("XDG_STATE_HOME", ".local/state")?,
            &base("XDG_CACHE_HOME", ".cache")?,
        ))
    }

    /// Build from the three XDG base directories (the `exodus` folder is
    /// appended to each).
    pub fn with_roots(config_home: &Path, state_home: &Path, cache_home: &Path) -> Self {
        Self {
            config: config_home.join(APP_DIR),
            state: state_home.join(APP_DIR),
            cache: cache_home.join(APP_DIR),
        }
    }

    /// Everything under one root, for tests: `root/{config,state,cache}`.
    pub fn under(root: &Path) -> Self {
        Self::with_roots(
            &root.join("config"),
            &root.join("state"),
            &root.join("cache"),
        )
    }

    /// `~/.config/exodus`.
    pub fn config_dir(&self) -> &Path {
        &self.config
    }

    /// `~/.config/exodus/config.toml`.
    pub fn config_file(&self) -> PathBuf {
        self.config.join("config.toml")
    }

    /// `~/.config/exodus/keybindings.reference.toml`.
    pub fn keybindings_reference(&self) -> PathBuf {
        self.config.join("keybindings.reference.toml")
    }

    /// `~/.config/exodus/themes`.
    pub fn themes_dir(&self) -> PathBuf {
        self.config.join("themes")
    }

    /// `~/.config/exodus/notes`.
    pub fn notes_dir(&self) -> PathBuf {
        self.config.join("notes")
    }

    /// `~/.local/state/exodus`.
    pub fn state_dir(&self) -> &Path {
        &self.state
    }

    /// `~/.cache/exodus`.
    pub fn cache_dir(&self) -> &Path {
        &self.cache
    }
}

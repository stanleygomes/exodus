//! O config ao vivo, sem GPUI: lido uma vez na abertura, atualizado pelas
//! edições externas (`ConfigWatcher`) e pelas da janela de Configurações.
//! Toda gravação passa por `ConfigWatcher::save`: só as seções que
//! mudaram, sobre o arquivo relido do disco (edição à mão em outra seção
//! sobrevive), só o que difere do padrão, comentários, campos
//! desconhecidos e valores inválidos escritos à mão preservados, sem eco.

use std::sync::mpsc::Receiver;

use exodus_core::config::{Config, ConfigChange, ConfigWatcher, Paths, Section, Warning};
use exodus_core::keymap::{Issue, Keymap, write_reference};

/// Config em uso + avisos + quem grava.
pub struct Store {
    config: Config,
    warnings: Vec<Warning>,
    keymap: Keymap,
    paths: Option<Paths>,
    watcher: Option<ConfigWatcher>,
    /// Última gravação que falhou (arquivo quebrado à mão, disco...).
    save_error: Option<String>,
}

impl Store {
    /// Lê o `config.toml`, regrava o `keybindings.reference.toml` (só se
    /// mudou) e começa a vigiar o arquivo. Sem `paths` = só o padrão.
    #[must_use]
    pub fn open(paths: Option<Paths>) -> (Self, Option<Receiver<ConfigChange>>) {
        let Some(paths) = paths else {
            return (Self::in_memory(Config::default(), None), None);
        };
        let (config, warnings) = load(&paths);
        write_keybindings_reference(&paths);
        let (watcher, rx) = start_watcher(&paths, &config);
        let mut store = Self::in_memory(config, Some(paths));
        store.warnings = warnings;
        store.watcher = watcher;
        (store, rx)
    }

    /// Sem vigia (testes, ou sem `HOME`).
    #[must_use]
    pub fn in_memory(config: Config, paths: Option<Paths>) -> Self {
        Self {
            keymap: Keymap::from_overrides(&config.keybindings),
            config,
            warnings: Vec::new(),
            paths,
            watcher: None,
            save_error: None,
        }
    }

    /// O config em uso.
    #[must_use]
    pub const fn config(&self) -> &Config {
        &self.config
    }

    /// O mapa de atalhos efetivo.
    #[must_use]
    pub const fn keymap(&self) -> &Keymap {
        &self.keymap
    }

    /// Avisos do arquivo (campo inválido, desconhecido, TOML quebrado).
    #[must_use]
    pub fn warnings(&self) -> &[Warning] {
        &self.warnings
    }

    /// Problemas do `[keybindings]`.
    #[must_use]
    pub fn issues(&self) -> &[Issue] {
        self.keymap.issues()
    }

    /// A última gravação falhou?
    #[must_use]
    pub fn save_error(&self) -> Option<&str> {
        self.save_error.as_deref()
    }

    /// Quantos avisos mostrar no ⚙.
    #[must_use]
    pub fn problem_count(&self) -> usize {
        self.warnings.len() + self.issues().len() + usize::from(self.save_error.is_some())
    }

    /// Caminhos (pasta de temas, arquivo).
    #[must_use]
    pub const fn paths(&self) -> Option<&Paths> {
        self.paths.as_ref()
    }

    /// Edição da janela: muda, grava pelo vigia e devolve as seções que
    /// mudaram. Gravar falhou = a mudança vale nesta execução e o erro
    /// fica em [`Self::save_error`].
    pub fn edit(&mut self, change: impl FnOnce(&mut Config)) -> Vec<Section> {
        let mut next = self.config.clone();
        change(&mut next);
        let changed = self.config.changed_sections(&next);
        if changed.is_empty() {
            return changed;
        }
        self.save_error = self.save(&next, &changed).err();
        self.set(next);
        changed
    }

    fn save(&self, config: &Config, sections: &[Section]) -> Result<(), String> {
        let result = match (&self.watcher, &self.paths) {
            (Some(w), _) => w.save(config, sections),
            (None, Some(p)) => config.save_sections(p, sections).map(|_| ()),
            (None, None) => Ok(()),
        };
        result.map_err(|e| {
            tracing::warn!(error = %e, "config.toml não gravado");
            crate::i18n::core_text::config_error(&e)
        })
    }

    /// Edição feita à mão no arquivo (do vigia).
    pub fn external(&mut self, change: ConfigChange) -> Vec<Section> {
        self.warnings = change.warnings;
        self.save_error = None;
        for w in &self.warnings {
            tracing::warn!(warning = %w, "config.toml");
        }
        self.set(change.config);
        change.changed
    }

    fn set(&mut self, config: Config) {
        if config.keybindings != self.config.keybindings {
            self.keymap = Keymap::from_overrides(&config.keybindings);
        }
        self.config = config;
    }
}

fn load(paths: &Paths) -> (Config, Vec<Warning>) {
    match Config::load(paths) {
        Ok(l) => (l.config, l.warnings),
        Err(e) => {
            tracing::warn!(error = %e, "config.toml ilegível: usando o padrão");
            (Config::default(), Vec::new())
        }
    }
}

/// `keybindings.reference.toml` (só grava se mudou).
fn write_keybindings_reference(paths: &Paths) {
    if let Err(e) = write_reference(paths) {
        tracing::warn!(error = %e, "keybindings.reference.toml não gravado");
    }
}

fn start_watcher(
    paths: &Paths,
    config: &Config,
) -> (Option<ConfigWatcher>, Option<Receiver<ConfigChange>>) {
    match ConfigWatcher::start(paths, config.clone()) {
        Ok((w, rx)) => (Some(w), Some(rx)),
        Err(e) => {
            tracing::warn!(error = %e, "config.toml sem recarga ao vivo");
            (None, None)
        }
    }
}

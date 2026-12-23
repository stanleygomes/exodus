//! O config como entidade do GPUI: a casca e a janela de Configurações
//! observam a mesma [`LiveConfig`]. Mudanças (do arquivo, da janela, do
//! modo claro/escuro do sistema ou do suporte a vidro) saem como
//! [`ConfigEvent`]; a casca aplica por seção.
//!
//! Os terminais leem o mapa de atalhos e o visual dos globais
//! [`ActiveKeymap`] e [`ActiveLook`] (sem precisar da casca).

use std::path::PathBuf;
use std::sync::{Arc, LazyLock};

use exodus_core::config::{Config, ConfigChange, Paths, Section};
use exodus_core::keymap::Keymap;
use exodus_core::keymap::import::{ensure_keybindings_section, keybindings_line};
use gpui::{App, Context, EventEmitter, Global, Task};

use super::look::Look;
use super::store::Store;
use super::themes::Catalog;
use crate::glass::{self, Support};
use crate::i18n::{self, Locale};

/// O que mudou.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigEvent {
    /// Seções do `config.toml` (edição à mão ou pela janela).
    Sections(Vec<Section>),
    /// Só os avisos mudaram (TOML quebrado à mão, por exemplo).
    Warnings,
    /// O sistema trocou entre claro e escuro (modo Automático).
    Scheme,
    /// O suporte a desfoque mudou (extensão ligada/desligada).
    Glass,
    /// Abrir um arquivo numa aba do editor ("Editar atalhos", "Abrir
    /// config.toml"), na linha (1 = a primeira).
    OpenFile {
        /// O arquivo.
        path: PathBuf,
        /// A linha.
        line: u32,
    },
}

/// Mapa de atalhos em uso (global do GPUI).
pub struct ActiveKeymap(pub Arc<Keymap>);

impl Global for ActiveKeymap {}

/// Visual dos terminais em uso (global do GPUI).
pub struct ActiveLook(pub Look);

impl Global for ActiveLook {}

/// A mono que `monospace` (fonte automática) vira nesta máquina (global do
/// GPUI): a prévia das Configurações desenha nela.
pub struct AutoMono(pub gpui::SharedString);

impl Global for AutoMono {}

static DEFAULT_KEYMAP: LazyLock<Arc<Keymap>> = LazyLock::new(|| Arc::new(Keymap::defaults()));

/// O mapa em uso; sem casca (testes, benchmark), o padrão.
#[must_use]
pub fn active_keymap(cx: &App) -> Arc<Keymap> {
    cx.try_global::<ActiveKeymap>()
        .map_or_else(|| Arc::clone(&DEFAULT_KEYMAP), |k| Arc::clone(&k.0))
}

/// O config ao vivo.
pub struct LiveConfig {
    store: Store,
    catalog: Catalog,
    system_dark: bool,
    glass: Support,
    _tasks: Vec<Task<()>>,
}

impl EventEmitter<ConfigEvent> for LiveConfig {}

impl LiveConfig {
    /// Lê o config, vigia o arquivo e detecta o vidro. `system_dark` = o
    /// modo do sistema agora (`window.appearance()`).
    pub fn new(paths: Option<Paths>, system_dark: bool, cx: &mut Context<Self>) -> Self {
        let (store, changes) = Store::open(paths);
        i18n::set_locale(Locale::resolve(&store.config().appearance.language));
        let catalog = store
            .paths()
            .map_or_else(Catalog::default, |p| Catalog::load(&p.themes_dir()));
        let mut tasks = vec![follow_glass(cx)];
        tasks.extend(changes.map(|rx| follow_file(rx, cx)));
        tasks.extend(
            store
                .paths()
                .and_then(|p| follow_themes(&p.themes_dir(), cx)),
        );
        Self {
            store,
            catalog,
            system_dark,
            glass: Support::default(),
            _tasks: tasks,
        }
    }

    /// Sem arquivo nem detecção (testes, benchmark).
    #[must_use]
    pub fn detached(config: Config) -> Self {
        Self {
            store: Store::in_memory(config, None),
            catalog: Catalog::default(),
            system_dark: true,
            glass: Support::default(),
            _tasks: Vec::new(),
        }
    }

    /// O config em uso.
    #[must_use]
    pub const fn config(&self) -> &Config {
        self.store.config()
    }

    /// Avisos, atalhos e caminhos.
    #[must_use]
    pub const fn store(&self) -> &Store {
        &self.store
    }

    /// Temas disponíveis.
    #[must_use]
    pub const fn catalog(&self) -> &Catalog {
        &self.catalog
    }

    /// Quem desfoca o fundo.
    #[must_use]
    pub const fn glass_support(&self) -> &Support {
        &self.glass
    }

    /// A lateral fica translúcida agora?
    #[must_use]
    pub const fn translucent(&self) -> bool {
        glass::translucent(self.store.config().appearance.glass, &self.glass)
    }

    /// O visual dos terminais agora.
    #[must_use]
    pub fn look(&self) -> Look {
        Look::resolve(self.store.config(), self.system_dark, &self.catalog)
    }

    /// O sistema está no modo escuro?
    #[must_use]
    pub const fn system_dark(&self) -> bool {
        self.system_dark
    }

    /// Edição da janela de Configurações (grava pelo vigia).
    pub fn edit(&mut self, change: impl FnOnce(&mut Config), cx: &mut Context<Self>) {
        let sections = self.store.edit(change);
        self.sync_language(cx);
        if !sections.is_empty() || self.store.save_error().is_some() {
            cx.emit(ConfigEvent::Sections(sections));
            cx.notify();
        }
    }

    /// "Editar atalhos": garante a seção `[keybindings]` (criada vazia, com
    /// o comentário do arquivo de referência) e pede a aba do editor nela.
    /// TOML quebrado à mão não é tocado: abre na seção, se achar, para
    /// consertar.
    pub fn open_keybindings(&mut self, cx: &mut Context<Self>) {
        let Some(paths) = self.store.paths() else {
            return;
        };
        let path = paths.config_file();
        let line = ensure_keybindings_section(paths).unwrap_or_else(|e| {
            tracing::warn!(error = %e, "[keybindings] não criada");
            std::fs::read_to_string(&path)
                .ok()
                .and_then(|t| keybindings_line(&t))
                .unwrap_or(1)
        });
        cx.emit(ConfigEvent::OpenFile { path, line });
    }

    /// "Abrir config.toml" (criado vazio se não existe).
    pub fn open_config_file(&mut self, cx: &mut Context<Self>) {
        let Some(paths) = self.store.paths() else {
            return;
        };
        let path = paths.config_file();
        if !path.exists() {
            let created = std::fs::create_dir_all(paths.config_dir())
                .and_then(|()| std::fs::write(&path, ""));
            if let Err(e) = created {
                tracing::warn!(error = %e, "config.toml não criado");
            }
        }
        cx.emit(ConfigEvent::OpenFile { path, line: 1 });
    }

    /// Relê `themes/` (ao abrir a tela Aparência e a cada mudança na
    /// pasta): tema novo aparece na galeria e o em uso repinta.
    pub fn reload_themes(&mut self, cx: &mut Context<Self>) {
        let Some(paths) = self.store.paths() else {
            return;
        };
        let catalog = Catalog::load(&paths.themes_dir());
        if catalog != self.catalog {
            self.catalog = catalog;
            cx.emit(ConfigEvent::Sections(vec![Section::Appearance]));
            cx.notify();
        }
    }

    /// O sistema trocou de modo.
    pub fn set_system_dark(&mut self, dark: bool, cx: &mut Context<Self>) {
        if dark != self.system_dark {
            self.system_dark = dark;
            cx.emit(ConfigEvent::Scheme);
            cx.notify();
        }
    }

    fn external(&mut self, change: ConfigChange, cx: &mut Context<Self>) {
        let sections = self.store.external(change);
        self.sync_language(cx);
        cx.emit(if sections.is_empty() {
            ConfigEvent::Warnings
        } else {
            ConfigEvent::Sections(sections)
        });
        cx.notify();
    }

    /// Troca o idioma ao vivo quando `[appearance] language` muda: o
    /// próximo quadro de todas as janelas já sai no idioma novo.
    fn sync_language(&self, cx: &mut Context<Self>) {
        let wanted = Locale::resolve(&self.store.config().appearance.language);
        if i18n::set_locale(wanted) {
            cx.refresh_windows();
        }
    }

    fn set_glass(&mut self, support: Support, cx: &mut Context<Self>) {
        if support != self.glass {
            self.glass = support;
            cx.emit(ConfigEvent::Glass);
            cx.notify();
        }
    }
}

/// Edições à mão: o vigia manda por um canal síncrono; uma thread repassa
/// para um canal assíncrono que a UI espera.
fn follow_file(
    rx: std::sync::mpsc::Receiver<ConfigChange>,
    cx: &mut Context<LiveConfig>,
) -> Task<()> {
    let (tx, arx) = async_channel::unbounded();
    let spawned = std::thread::Builder::new()
        .name("exodus-config".into())
        .spawn(move || {
            for change in rx {
                if tx.send_blocking(change).is_err() {
                    return;
                }
            }
        });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "thread do config não subiu");
    }
    cx.spawn(async move |this, cx| {
        while let Ok(change) = arx.recv().await {
            if this.update(cx, |l, cx| l.external(change, cx)).is_err() {
                return;
            }
        }
    })
}

/// Quanto esperar depois do último evento de `themes/` (o editor grava
/// em vários passos).
const THEMES_SETTLE: std::time::Duration = std::time::Duration::from_millis(80);

/// Tema criado, editado ou apagado em `themes/` (por um agente, à mão)
/// vale na hora, sem reiniciar. A pasta é criada se falta: sem ela não há
/// o que vigiar.
fn follow_themes(dir: &std::path::Path, cx: &mut Context<LiveConfig>) -> Option<Task<()>> {
    if let Err(e) = std::fs::create_dir_all(dir) {
        tracing::warn!(error = %e, "pasta de temas não criada");
        return None;
    }
    let (watcher, rx) = crate::dir_watch::watch(dir)
        .inspect_err(|e| tracing::warn!(error = %e, "pasta de temas sem vigia"))
        .ok()?;
    Some(cx.spawn(async move |this, cx| {
        let _watcher = watcher;
        while rx.recv().await.is_ok() {
            cx.background_executor().timer(THEMES_SETTLE).await;
            while rx.try_recv().is_ok() {}
            if this.update(cx, LiveConfig::reload_themes).is_err() {
                return;
            }
        }
    }))
}

fn follow_glass(cx: &mut Context<LiveConfig>) -> Task<()> {
    let rx = glass::watch();
    cx.spawn(async move |this, cx| {
        while let Ok(support) = rx.recv().await {
            if this.update(cx, |l, cx| l.set_glass(support, cx)).is_err() {
                return;
            }
        }
    })
}

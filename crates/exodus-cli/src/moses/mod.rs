//! `exodus moses routine …`: as rotinas do Moses sem janela (PLAN § 7.9).
//! É por aqui que o agente agenda; cada mudança já deixa os timers do
//! `systemd --user` iguais à pasta. O timer chama `routine run <id>
//! --scheduled`.

use exodus_core::config::{Config, Paths};
use exodus_core::moses::cron::When;
use exodus_core::moses::routine::valid_id;
use exodus_core::moses::runs::{self, Run, Runs};
use exodus_core::moses::systemd::{self, Launcher, UserSystemctl};
use exodus_core::moses::{Home, MosesCommand, MosesError, Routine, RoutineStore};

pub mod args;

pub use args::{MosesCmd, WhenArg, parse};

/// Tudo que um pedido precisa: a pasta e o `[moses]` do config.
pub struct Context {
    /// A pasta do Moses.
    pub home: Home,
    /// As rotinas.
    pub store: RoutineStore,
    paths: Paths,
    config: exodus_core::config::Moses,
}

impl Context {
    /// Do ambiente.
    ///
    /// # Errors
    /// Sem `HOME`.
    pub fn load() -> Result<Self, MosesError> {
        let paths = Paths::from_env().map_err(|e| MosesError::Io {
            path: "HOME".to_owned(),
            source: std::io::Error::other(e),
        })?;
        let config = Config::load(&paths)
            .map(|l| l.config.moses)
            .unwrap_or_default();
        let home = Home::new(&paths);
        // Num host que só roda o agente (aberto de outro Exodus), o config
        // daqui não tem o `[moses]`: vale o que a pasta guardou ao abrir.
        let config = match home.read_agent() {
            Some(saved) if config.command.trim().is_empty() => saved,
            _ => config,
        };
        let store = RoutineStore::new(home.routines_dir());
        Ok(Self {
            home,
            store,
            paths,
            config,
        })
    }

    /// Deixa os timers iguais à pasta.
    ///
    /// # Errors
    /// Quando o `systemctl` falha.
    pub fn sync(&self) -> Result<(), MosesError> {
        let launcher = Launcher {
            exodus: self_path(),
            path: std::env::var("PATH").unwrap_or_default(),
        };
        let routines = self.store.list().routines;
        systemd::sync(
            &systemd::unit_dir(&self.paths),
            &routines,
            &launcher,
            &UserSystemctl,
        )
    }

    /// Cria uma rotina e liga o timer.
    ///
    /// # Errors
    /// Quando o quando não vale, não grava ou o timer não liga.
    pub fn add(&self, name: &str, when: &WhenArg, prompt: &str) -> Result<Routine, MosesError> {
        let routine = Routine {
            id: self.store.fresh_id(name),
            name: name.trim().to_owned(),
            when: when.parse()?,
            prompt: prompt.to_owned(),
            enabled: true,
        };
        self.store.save(&routine)?;
        self.sync()?;
        Ok(routine)
    }

    /// Uma rotina pelo id (recusa id que sairia da pasta).
    ///
    /// # Errors
    /// Quando não existe.
    pub fn get(&self, id: &str) -> Result<Routine, MosesError> {
        if !valid_id(id) {
            return Err(MosesError::NoRoutine(id.to_owned()));
        }
        self.store.get(id)
    }

    /// Muda e refaz o timer.
    ///
    /// # Errors
    /// Como em [`Context::add`].
    pub fn edit(&self, cmd: &MosesCmd) -> Result<Routine, MosesError> {
        let MosesCmd::Edit {
            id,
            name,
            when,
            prompt,
            enabled,
        } = cmd
        else {
            return Err(MosesError::NoRoutine(String::new()));
        };
        let mut r = self.get(id)?;
        if let Some(n) = name {
            n.trim().clone_into(&mut r.name);
        }
        if let Some(w) = when {
            r.when = w.parse()?;
        }
        if let Some(p) = prompt {
            p.clone_into(&mut r.prompt);
        }
        if let Some(e) = enabled {
            r.enabled = *e;
        }
        self.store.save(&r)?;
        self.sync()?;
        Ok(r)
    }

    /// Apaga e tira o timer.
    ///
    /// # Errors
    /// Quando não existe.
    pub fn remove(&self, id: &str) -> Result<(), MosesError> {
        self.get(id)?;
        self.store.remove(id)?;
        self.sync()
    }

    /// Roda agora e espera. Do timer, a de uma vez só se desliga.
    ///
    /// # Errors
    /// Moses sem configurar, rotina que não existe ou agente que não abre.
    pub fn run(&self, id: &str, scheduled: bool) -> Result<Run, MosesError> {
        let mut routine = self.get(id)?;
        // Falhou antes do agente: fica anotado nas execuções, para o Moses
        // e o painel saberem (sem isso, só o journal do systemd sabia).
        let exodus = self_path();
        let setup = exodus_core::moses::Setup {
            exodus: Some(&exodus),
            agent: &self.config,
        };
        let ready = MosesCommand::parse(&self.config.command)
            .and_then(|c| self.home.prepare(&setup).map(|()| c));
        let command = match ready {
            Ok(c) => c,
            Err(e) => {
                let _ = runs::failed(&self.home, id, &e.to_string());
                return Err(e);
            }
        };
        let run = runs::run(&self.home, &routine, &command, self.config.skip_permissions)?;
        if scheduled && matches!(routine.when, When::Once(_)) {
            routine.enabled = false;
            self.store.save(&routine)?;
            self.sync()?;
        }
        Ok(run)
    }

    /// As execuções de uma rotina.
    ///
    /// # Errors
    /// Quando ela não existe.
    pub fn runs(&self, id: &str) -> Result<Runs, MosesError> {
        self.get(id)?;
        Ok(Runs::of(&self.home, id))
    }
}

/// Como chamar este binário de fora (o AppImage se chama pelo arquivo dele).
#[must_use]
pub fn self_path() -> String {
    if let Some(image) = std::env::var_os("APPIMAGE").filter(|p| !p.is_empty()) {
        return image.to_string_lossy().into_owned();
    }
    std::env::current_exe().map_or_else(
        |_| "exodus".to_owned(),
        |p| p.to_string_lossy().into_owned(),
    )
}

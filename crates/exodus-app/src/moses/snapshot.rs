//! O que o painel do Moses mostra, lido do disco sem GPUI (numa thread de
//! fundo): as rotinas, a próxima vez de cada uma (do `systemd`) e a última
//! execução.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use exodus_core::moses::cron::When;
use exodus_core::moses::runs::{Run, Runs};
use exodus_core::moses::systemd::{Systemctl, UserSystemctl, next_runs};
use exodus_core::moses::{Home, MosesError, RoutineStore};

/// Uma rotina na lista.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutineLine {
    /// O id.
    pub id: String,
    /// O nome.
    pub name: String,
    /// Quando, como foi escrito (cron ou data).
    pub when: String,
    /// De uma vez só?
    pub once: bool,
    /// Ligada?
    pub enabled: bool,
    /// A próxima vez (segundos Unix), se o timer está de pé.
    pub next: Option<u64>,
    /// A última execução.
    pub last: Option<Run>,
    /// A saída da última execução.
    pub log: Option<PathBuf>,
}

/// O que a pasta tem agora.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    /// Em ordem de nome.
    pub routines: Vec<RoutineLine>,
    /// Quantos arquivos de rotina não leram.
    pub broken: usize,
    /// Quantos assuntos em aberto o `MEMORY.md` tem (o follow-up).
    pub open: usize,
}

impl Snapshot {
    /// Lê a pasta e o `systemd`.
    #[must_use]
    pub fn load(home: &Home) -> Self {
        Self::load_with(home, &UserSystemctl)
    }

    /// Como [`Snapshot::load`], com outro `systemctl` (testes).
    #[must_use]
    pub fn load_with(home: &Home, ctl: &dyn Systemctl) -> Self {
        let listing = RoutineStore::new(home.routines_dir()).list();
        let next: HashMap<String, u64> = if listing.routines.is_empty() {
            HashMap::new()
        } else {
            next_runs(ctl)
        };
        let routines = listing
            .routines
            .into_iter()
            .map(|r| {
                let runs = Runs::of(home, &r.id);
                let last = runs.last();
                RoutineLine {
                    next: next.get(&r.id).copied().filter(|_| r.enabled),
                    log: last.as_ref().map(|l| runs.log(l)),
                    last,
                    once: matches!(r.when, When::Once(_)),
                    when: r.when.text().to_owned(),
                    enabled: r.enabled,
                    name: r.name,
                    id: r.id,
                }
            })
            .collect();
        Self {
            routines,
            broken: listing.broken.len(),
            open: home.open_items().len(),
        }
    }
}

/// Uma pasta que veio de outro host: o `systemd` de lá não se vê daqui.
struct Elsewhere;

impl Systemctl for Elsewhere {
    fn run(&self, _: &[&str]) -> Result<String, MosesError> {
        Ok("[]".to_owned())
    }
}

impl Snapshot {
    /// A cópia em `copy` da pasta de outro host, que lá fica em `dir`: sem
    /// a próxima vez, e as saídas apontam para o caminho de lá (o editor
    /// abre pelo host).
    #[must_use]
    pub fn load_copy(copy: &Home, dir: &Path) -> Self {
        let mut snap = Self::load_with(copy, &Elsewhere);
        for r in &mut snap.routines {
            r.log = r
                .log
                .take()
                .and_then(|l| l.strip_prefix(copy.dir()).ok().map(|rel| dir.join(rel)));
        }
        snap
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NoTimers;

    impl Systemctl for NoTimers {
        fn run(&self, _: &[&str]) -> Result<String, MosesError> {
            Ok(r#"[{"next":5000000,"unit":"exodus-moses-a.timer"}]"#.to_owned())
        }
    }

    #[test]
    fn le_as_rotinas_com_a_proxima_vez() {
        let tmp = tempfile::tempdir().unwrap();
        let home = Home::at(tmp.path().to_owned());
        home.prepare(&exodus_core::moses::Setup {
            exodus: Some("exodus"),
            agent: &exodus_core::config::Moses::default(),
        })
        .unwrap();
        let routines = home.routines_dir();
        std::fs::write(
            routines.join("a.toml"),
            "name = \"A\"\ncron = \"0 9 * * *\"\nprompt = \"p\"",
        )
        .unwrap();
        std::fs::write(routines.join("b.toml"), "nada").unwrap();
        let snap = Snapshot::load_with(&home, &NoTimers);
        assert_eq!(snap.broken, 1);
        assert_eq!(snap.routines.len(), 1);
        assert_eq!(snap.routines[0].next, Some(5));
        assert_eq!(snap.routines[0].when, "0 9 * * *");
        assert!(snap.routines[0].last.is_none());
    }

    #[test]
    fn a_copia_de_outro_host_aponta_as_saidas_para_la() {
        let tmp = tempfile::tempdir().unwrap();
        let copy = Home::at(tmp.path().join("copy"));
        std::fs::create_dir_all(copy.routines_dir()).unwrap();
        std::fs::write(
            copy.routines_dir().join("a.toml"),
            "name = \"A\"\ncron = \"0 9 * * *\"\nprompt = \"p\"",
        )
        .unwrap();
        let runs = copy.runs_dir().join("a");
        std::fs::create_dir_all(&runs).unwrap();
        std::fs::write(
            runs.join("100.json"),
            r#"{"started":100,"finished":101,"code":0}"#,
        )
        .unwrap();
        let there = Path::new("/home/vps/.config/exodus/moses");
        let snap = Snapshot::load_copy(&copy, there);
        let line = &snap.routines[0];
        assert_eq!(line.next, None);
        assert_eq!(
            line.log.as_deref(),
            Some(there.join("runs/a/100.log").as_path())
        );
    }
}

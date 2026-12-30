//! O que as rotinas fizeram desde a última conversa: o resumo que vai na
//! primeira mensagem quando o Moses abre (ele conta nas boas-vindas).
//! A última abertura fica em `.opened` na pasta dele.

use super::MosesError;
use super::home::Home;
use super::routine::RoutineStore;
use super::runs::Runs;

/// O resumo das execuções.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Recap {
    /// Quantas rodaram (terminadas ou não).
    pub runs: usize,
    /// Os nomes das rotinas que falharam, sem repetir.
    pub failed: Vec<String>,
    /// Quantas ainda estão rodando.
    pub running: usize,
}

impl Recap {
    /// Nada rodou.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.runs == 0
    }
}

impl Home {
    /// A última abertura (segundos Unix), se já abriu.
    #[must_use]
    pub fn opened(&self) -> Option<u64> {
        let text = std::fs::read_to_string(self.dir().join(".opened")).ok()?;
        text.trim().parse().ok()
    }

    /// Anota a abertura de agora.
    ///
    /// # Errors
    /// Quando a pasta não grava.
    pub fn mark_opened(&self, now: u64) -> Result<(), MosesError> {
        let path = self.dir().join(".opened");
        std::fs::write(&path, now.to_string()).map_err(|e| MosesError::io(&path, e))
    }

    /// O que rodou depois de `since` (tudo, sem abertura anterior).
    #[must_use]
    pub fn recap(&self, since: Option<u64>) -> Recap {
        let store = RoutineStore::new(self.routines_dir());
        let mut out = Recap::default();
        for routine in store.list().routines {
            let runs = Runs::of(self, &routine.id).list();
            let new = runs.iter().filter(|r| since.is_none_or(|s| r.started > s));
            let mut failed = false;
            for run in new {
                out.runs += 1;
                match run.finished {
                    None => out.running += 1,
                    Some(_) if !run.ok() => failed = true,
                    Some(_) => {}
                }
            }
            if failed {
                out.failed.push(routine.name.clone());
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::moses::runs::Run;

    fn note(home: &Home, id: &str, run: &Run) {
        let dir = home.runs_dir().join(id);
        std::fs::create_dir_all(&dir).unwrap();
        let text = serde_json::to_string(run).unwrap();
        std::fs::write(dir.join(format!("{}.json", run.started)), text).unwrap();
    }

    #[test]
    fn conta_o_que_rodou_depois_da_ultima_abertura() {
        let tmp = tempfile::tempdir().unwrap();
        let home = Home::at(tmp.path().to_owned());
        home.prepare(&crate::moses::Setup {
            exodus: Some("exodus"),
            agent: &crate::config::Moses::default(),
        })
        .unwrap();
        let store = RoutineStore::new(home.routines_dir());
        for (id, name) in [("a", "Resumo"), ("b", "Backup")] {
            let text = format!("name = \"{name}\"\ncron = \"0 9 * * *\"\nprompt = \"x\"\n");
            std::fs::write(home.routines_dir().join(format!("{id}.toml")), text).unwrap();
        }
        assert_eq!(store.list().routines.len(), 2);
        let run = |started, code: Option<i32>| Run {
            started,
            finished: code.map(|_| started + 1),
            code,
        };
        note(&home, "a", &run(10, Some(0)));
        note(&home, "a", &run(30, Some(0)));
        note(&home, "b", &run(40, Some(1)));
        note(&home, "b", &run(50, None));
        assert_eq!(home.opened(), None);
        assert_eq!(home.recap(None).runs, 4);
        home.mark_opened(20).unwrap();
        let recap = home.recap(home.opened());
        assert_eq!(recap.runs, 3);
        assert_eq!(recap.failed, ["Backup"]);
        assert_eq!(recap.running, 1);
        assert!(home.recap(Some(99)).is_empty());
    }
}

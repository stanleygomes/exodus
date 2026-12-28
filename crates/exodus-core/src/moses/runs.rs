//! As execuções das rotinas: o agente sem tela, na pasta do Moses, com a
//! saída em `runs/<id>/<início>.log` e o resumo em `<início>.json`.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::MosesError;
use super::command::MosesCommand;
use super::home::Home;
use super::routine::Routine;

/// Quantas execuções de cada rotina ficam guardadas.
const KEEP: usize = 30;

/// Uma execução.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Run {
    /// Começo, em segundos Unix (também o nome dos arquivos).
    pub started: u64,
    /// Fim; `None` = rodando (ou o processo morreu sem anotar).
    pub finished: Option<u64>,
    /// Código de saída do agente.
    pub code: Option<i32>,
}

impl Run {
    /// Terminou bem?
    #[must_use]
    pub const fn ok(&self) -> bool {
        matches!(self.code, Some(0))
    }
}

/// As execuções de uma rotina.
#[derive(Debug, Clone)]
pub struct Runs {
    dir: PathBuf,
}

impl Runs {
    /// As de `id`.
    #[must_use]
    pub fn of(home: &Home, id: &str) -> Self {
        Self {
            dir: home.runs_dir().join(id),
        }
    }

    /// A mais recente primeiro.
    #[must_use]
    pub fn list(&self) -> Vec<Run> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut runs: Vec<Run> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "json"))
            .filter_map(|p| serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok())
            .collect();
        runs.sort_by_key(|r| std::cmp::Reverse(r.started));
        runs
    }

    /// A última.
    #[must_use]
    pub fn last(&self) -> Option<Run> {
        self.list().into_iter().next()
    }

    /// A saída de uma execução.
    #[must_use]
    pub fn log(&self, run: &Run) -> PathBuf {
        self.dir.join(format!("{}.log", run.started))
    }

    fn note(&self, run: &Run) -> Result<(), MosesError> {
        let path = self.dir.join(format!("{}.json", run.started));
        let text = serde_json::to_string(run).unwrap_or_default();
        std::fs::write(&path, text).map_err(|e| MosesError::io(&path, e))
    }

    /// Tira as mais velhas além de [`KEEP`].
    fn prune(&self) {
        for old in self.list().iter().skip(KEEP) {
            let _ = std::fs::remove_file(self.log(old));
            let _ = std::fs::remove_file(self.dir.join(format!("{}.json", old.started)));
        }
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// O pedido que o agente recebe numa execução.
#[must_use]
pub fn routine_prompt(routine: &Routine) -> String {
    format!(
        "Routine \"{}\" ({}) is running on its own, with no one watching.\n\n{}",
        routine.name, routine.id, routine.prompt
    )
}

/// Roda a rotina agora e espera acabar.
///
/// # Errors
/// Quando a pasta não grava ou o agente não abre.
pub fn run(
    home: &Home,
    routine: &Routine,
    command: &MosesCommand,
    skip: bool,
) -> Result<Run, MosesError> {
    let runs = Runs::of(home, &routine.id);
    std::fs::create_dir_all(&runs.dir).map_err(|e| MosesError::io(&runs.dir, e))?;
    let mut record = Run {
        started: now(),
        finished: None,
        code: None,
    };
    runs.note(&record)?;
    let log_path = runs.log(&record);
    let log = std::fs::File::create(&log_path).map_err(|e| MosesError::io(&log_path, e))?;
    let err = log.try_clone().map_err(|e| MosesError::io(&log_path, e))?;
    let words = command.batch(skip, &routine_prompt(routine));
    let status = spawn(&words, home.dir(), log, err);
    record.finished = Some(now());
    record.code = Some(status.as_ref().map_or(-1, |s| s.code().unwrap_or(-1)));
    runs.note(&record)?;
    runs.prune();
    let program = words
        .first()
        .map_or(command.program.as_str(), String::as_str);
    if let Err(e) = &status {
        append(
            &log_path,
            &format!("Exodus: {program} did not start: {e}\n"),
        );
    }
    status.map_err(|e| MosesError::io(Path::new(program), e))?;
    Ok(record)
}

/// Anota uma execução que falhou antes de o agente abrir (Moses sem
/// configurar, pasta que não grava): o motivo vai no log, com código -1.
///
/// # Errors
/// Quando a pasta das execuções não grava.
pub fn failed(home: &Home, id: &str, why: &str) -> Result<Run, MosesError> {
    let runs = Runs::of(home, id);
    std::fs::create_dir_all(&runs.dir).map_err(|e| MosesError::io(&runs.dir, e))?;
    let started = now();
    let record = Run {
        started,
        finished: Some(started),
        code: Some(-1),
    };
    let log = runs.log(&record);
    std::fs::write(&log, format!("Exodus: the routine did not start: {why}\n"))
        .map_err(|e| MosesError::io(&log, e))?;
    runs.note(&record)?;
    runs.prune();
    Ok(record)
}

/// Junta ao log; se nem isso grava, o erro do agente já sobe sozinho.
fn append(path: &Path, text: &str) {
    use std::io::Write as _;
    let file = std::fs::OpenOptions::new().append(true).open(path);
    let _ = file.and_then(|mut f| f.write_all(text.as_bytes()));
}

fn spawn(
    words: &[String],
    dir: &Path,
    out: std::fs::File,
    err: std::fs::File,
) -> std::io::Result<std::process::ExitStatus> {
    let (program, args) = words
        .split_first()
        .ok_or_else(|| std::io::Error::other("empty command"))?;
    Command::new(program)
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err)
        .status()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lista_da_mais_nova_e_guarda_poucas() {
        let tmp = tempfile::tempdir().unwrap();
        let home = Home::at(tmp.path().to_owned());
        let runs = Runs::of(&home, "r");
        std::fs::create_dir_all(&runs.dir).unwrap();
        for started in 0..(KEEP as u64 + 3) {
            let run = Run {
                started,
                finished: Some(started + 1),
                code: Some(0),
            };
            runs.note(&run).unwrap();
        }
        runs.prune();
        let list = runs.list();
        assert_eq!(list.len(), KEEP);
        assert_eq!(list[0].started, KEEP as u64 + 2);
        assert!(list[0].ok());
    }
}

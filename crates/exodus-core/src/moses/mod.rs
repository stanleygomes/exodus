//! O Moses, o agente da máquina (PLAN § 7.9): a pasta dele ([`home`]), o
//! comando do agente ([`command`], [`tune`]), as rotinas ([`routine`],
//! [`cron`]), o disparo pelo `systemd --user` ([`systemd`]) e as execuções
//! ([`runs`]), a foto ([`photo`]) e o resumo delas na abertura ([`recap`]). A conversa é um terminal do Rex: aqui não há nada de tela.

pub mod bundle;
pub mod command;
pub mod cron;
pub mod home;
pub mod photo;
pub mod recap;
pub mod routine;
pub mod runs;
pub mod seed;
pub mod systemd;
pub mod tune;

#[cfg(test)]
mod tests;

use std::path::Path;

pub use command::MosesCommand;
pub use home::Home;
pub use routine::{Routine, RoutineStore};
pub use seed::Setup;

/// O que pode dar errado no Moses.
#[derive(Debug, thiserror::Error)]
pub enum MosesError {
    /// `[moses] command` vazio.
    #[error("Moses is not configured")]
    NotConfigured,
    /// Agente que o Moses não sabe abrir.
    #[error("unknown agent: {0} (claude, codex or gemini)")]
    UnknownAgent(String),
    /// Aspas sem fechar no comando.
    #[error("unclosed quote in the command")]
    Quote,
    /// Cron que não vale.
    #[error("invalid cron: {0:?} (minute hour day month weekday)")]
    BadCron(String),
    /// Dia do mês e da semana juntos.
    #[error("cron sets both the day of the month and of the week: {0:?}")]
    DayAndWeekday(String),
    /// Data que não vale.
    #[error("invalid date: {0:?} (YYYY-MM-DD HH:MM)")]
    BadDate(String),
    /// Arquivo de rotina que não lê.
    #[error("routine {0}: missing or invalid {1}")]
    BadRoutine(String, String),
    /// Rotina que não existe.
    #[error("no routine {0}")]
    NoRoutine(String),
    /// Sem `systemctl`.
    #[error("systemctl not found: routines need systemd")]
    NoSystemd,
    /// O `systemctl` recusou.
    #[error("systemctl: {0}")]
    Systemctl(String),
    /// A foto escolhida não é uma imagem que dá para mostrar.
    #[error("not an image: {0} (png, jpg, webp or gif)")]
    NotImage(String),
    /// Ler ou gravar falhou.
    #[error("{path}: {source}")]
    Io {
        /// O arquivo.
        path: String,
        /// A causa.
        source: std::io::Error,
    },
}

impl MosesError {
    pub(crate) fn io(path: &Path, source: std::io::Error) -> Self {
        Self::Io {
            path: path.display().to_string(),
            source,
        }
    }
}

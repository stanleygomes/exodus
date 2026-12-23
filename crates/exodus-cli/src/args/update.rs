//! Os argumentos de `version` e `update`.

use super::{ArgsError, Command, usage};

/// `version` e `update`: rodam sem janela.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateCmd {
    /// `version`: a versão e como foi instalado.
    Version,
    /// `update --check`: há versão nova?
    Check,
    /// `update --list`: as últimas releases.
    List,
    /// `update [versão]`: instala a versão (`None` = a última).
    Install(Option<String>),
}

/// `update`, `update --check`, `update --list`, `update <versão>`.
pub(super) fn update(args: &[String]) -> Result<Command, ArgsError> {
    let bad = || ArgsError::Usage(usage("update"));
    Ok(Command::Update(match args {
        [] => UpdateCmd::Install(None),
        [f] if f == "--check" => UpdateCmd::Check,
        [f] if f == "--list" => UpdateCmd::List,
        [f] if f.starts_with('-') => return Err(ArgsError::UnknownOption(f.clone())),
        [v] => UpdateCmd::Install(Some(exodus_core::update::normalize(v).ok_or_else(bad)?)),
        _ => return Err(bad()),
    }))
}

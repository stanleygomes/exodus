//! Os argumentos de `theme` e `skill`.

use std::path::PathBuf;

use super::{ArgsError, Command, file_arg, usage};
use crate::api::AppCall;
use crate::skill::SkillAgent;

/// `theme check|install`: rodam sem janela.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThemeCmd {
    /// Valida um arquivo de tema.
    Check(PathBuf),
    /// Valida e grava na pasta de temas.
    Install {
        /// O arquivo.
        file: PathBuf,
        /// `--name`: nome do tema (padrão: o do arquivo).
        name: Option<String>,
    },
}

/// `skill [install [--agent a]… [--dir d]]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkillCmd {
    /// Mostra a skill.
    Print,
    /// Grava `SKILL.md` na pasta de skills de cada agente.
    Install {
        /// `--agent` (repetível, vírgula ou `all`); vazio = os achados.
        agents: Vec<SkillAgent>,
        /// `--dir`: mais uma pasta de skills.
        dir: Option<PathBuf>,
    },
}

/// `theme [list | set <nome> [--show] | check <arquivo> | install <arquivo>
/// [--name n]]`.
pub(super) fn theme(args: &[String]) -> Result<Command, ArgsError> {
    let bad = || ArgsError::Usage(usage("theme"));
    let (sub, rest) = match args.split_first() {
        Some((sub, rest)) => (sub.as_str(), rest),
        None => ("list", &[][..]),
    };
    let (flags, words) = split_flags(rest)?;
    let flag = |f: &str| flags.iter().find(|(k, _)| k == f).map(|(_, v)| v.clone());
    let only = |allowed: &[&str]| flags.iter().all(|(k, _)| allowed.contains(&k.as_str()));
    Ok(match (sub, words.as_slice()) {
        ("list", []) if flags.is_empty() => Command::App(AppCall::Themes),
        ("set", [name]) if only(&["--show"]) => Command::App(AppCall::SetTheme {
            name: name.clone(),
            show: flag("--show").is_some(),
        }),
        ("check", [file]) if flags.is_empty() => Command::Theme(ThemeCmd::Check(file_arg(file)?)),
        ("install", [file]) if only(&["--name"]) => Command::Theme(ThemeCmd::Install {
            file: file_arg(file)?,
            name: flag("--name").flatten(),
        }),
        _ => return Err(bad()),
    })
}

/// `skill`, `skill install [--agent a]… [--dir d]`.
pub(super) fn skill(args: &[String]) -> Result<Command, ArgsError> {
    let bad = || ArgsError::Usage(usage("skill"));
    let (flags, words) = split_flags(args)?;
    let (mut agents, mut dir) = (Vec::new(), None);
    for (k, v) in flags {
        match (k.as_str(), v) {
            ("--dir", Some(d)) => dir = Some(PathBuf::from(d)),
            ("--agent", Some(list)) => agents.extend(agent_list(&list)?),
            _ => return Err(bad()),
        }
    }
    Ok(Command::Skill(match words.as_slice() {
        [] if agents.is_empty() && dir.is_none() => SkillCmd::Print,
        [w] if w == "install" => SkillCmd::Install { agents, dir },
        _ => return Err(bad()),
    }))
}

/// `claude,codex` ou `all`.
fn agent_list(list: &str) -> Result<Vec<SkillAgent>, ArgsError> {
    if list == "all" {
        return Ok(SkillAgent::ALL.to_vec());
    }
    list.split(',')
        .map(|a| SkillAgent::parse(a.trim()).ok_or_else(|| ArgsError::UnknownAgent(a.to_owned())))
        .collect()
}

type Flags = Vec<(String, Option<String>)>;

/// Separa `--show`, `--name n`/`--name=n`, `--dir d` e `--agent a` das
/// palavras.
fn split_flags(args: &[String]) -> Result<(Flags, Vec<String>), ArgsError> {
    let (mut flags, mut words) = (Vec::new(), Vec::new());
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.split_once('=') {
            Some((k @ ("--name" | "--dir" | "--agent"), v)) => {
                flags.push((k.to_owned(), Some(v.to_owned())))
            }
            _ => match a.as_str() {
                "--show" => flags.push((a.clone(), None)),
                "--name" | "--dir" | "--agent" => {
                    let v = it.next().ok_or_else(|| ArgsError::NoValue(a.clone()))?;
                    flags.push((a.clone(), Some(v.clone())));
                }
                s if s.starts_with('-') => return Err(ArgsError::UnknownOption(a.clone())),
                _ => words.push(a.clone()),
            },
        }
    }
    Ok((flags, words))
}

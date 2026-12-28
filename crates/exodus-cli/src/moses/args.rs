//! Os argumentos de `exodus moses routine …`.

use exodus_core::moses::MosesError;
use exodus_core::moses::cron::{Cron, When};

use crate::args::{ArgsError, Command, usage};

/// O pedido de `exodus moses`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MosesCmd {
    /// Todas.
    List,
    /// Uma.
    Show(String),
    /// Cria.
    Add {
        /// `--name`.
        name: String,
        /// `--cron` ou `--at`.
        when: WhenArg,
        /// `--prompt`.
        prompt: String,
    },
    /// Muda o que veio.
    Edit {
        /// A rotina.
        id: String,
        /// `--name`.
        name: Option<String>,
        /// `--cron` ou `--at`.
        when: Option<WhenArg>,
        /// `--prompt`.
        prompt: Option<String>,
        /// `--enable`/`--disable`.
        enabled: Option<bool>,
    },
    /// Apaga.
    Remove(String),
    /// Roda agora (`--scheduled`: foi o timer).
    Run {
        /// A rotina.
        id: String,
        /// Chamada pelo timer: a de uma vez só se desliga depois.
        scheduled: bool,
    },
    /// As execuções.
    Runs(String),
    /// Refaz os timers a partir da pasta.
    Sync,
}

/// Quando, como veio na linha de comando.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WhenArg {
    /// `--cron`.
    Cron(String),
    /// `--at`.
    At(String),
}

impl WhenArg {
    pub(super) fn parse(&self) -> Result<When, MosesError> {
        match self {
            Self::Cron(c) => Cron::parse(c).map(When::Cron),
            Self::At(at) => When::once(at),
        }
    }
}

#[derive(Default)]
struct Flags {
    name: Option<String>,
    when: Option<WhenArg>,
    prompt: Option<String>,
    enabled: Option<bool>,
    scheduled: bool,
    rest: Vec<String>,
}

fn flags(args: &[String]) -> Result<Flags, ArgsError> {
    let mut f = Flags::default();
    let mut it = args.iter().cloned();
    while let Some(arg) = it.next() {
        let (flag, inline) = match arg.split_once('=') {
            Some((k, v)) if k.starts_with("--") => (k.to_owned(), Some(v.to_owned())),
            _ => (arg.clone(), None),
        };
        let mut value = |flag: &str| {
            inline
                .clone()
                .or_else(|| it.next())
                .ok_or_else(|| ArgsError::NoValue(flag.to_owned()))
        };
        match flag.as_str() {
            "--name" => f.name = Some(value(&flag)?),
            "--cron" => f.when = Some(WhenArg::Cron(value(&flag)?)),
            "--at" => f.when = Some(WhenArg::At(value(&flag)?)),
            "--prompt" => f.prompt = Some(value(&flag)?),
            "--enable" => f.enabled = Some(true),
            "--disable" => f.enabled = Some(false),
            "--scheduled" => f.scheduled = true,
            s if s.starts_with("--") => return Err(ArgsError::UnknownOption(arg)),
            _ => f.rest.push(arg),
        }
    }
    Ok(f)
}

/// `moses routine <list|show|add|edit|rm|run|runs|sync> …`.
///
/// # Errors
/// Argumentos que não casam com o uso.
pub fn parse(args: &[String]) -> Result<Command, ArgsError> {
    let bad = || ArgsError::Usage(usage("moses"));
    let (Some("routine" | "routines"), rest) =
        (args.first().map(String::as_str), &args[1.min(args.len())..])
    else {
        return Err(bad());
    };
    let sub = rest.first().map(String::as_str);
    let f = flags(rest.get(1..).unwrap_or_default())?;
    let one = || match f.rest.as_slice() {
        [id] => Ok(id.clone()),
        _ => Err(bad()),
    };
    let cmd = match sub {
        None | Some("list") if f.rest.is_empty() => MosesCmd::List,
        Some("show") => MosesCmd::Show(one()?),
        Some("rm" | "remove") => MosesCmd::Remove(one()?),
        Some("runs") => MosesCmd::Runs(one()?),
        Some("sync") if f.rest.is_empty() => MosesCmd::Sync,
        Some("run") => MosesCmd::Run {
            id: one()?,
            scheduled: f.scheduled,
        },
        Some("add") => {
            let (Some(name), Some(when), Some(prompt)) =
                (f.name.clone(), f.when.clone(), f.prompt.clone())
            else {
                return Err(bad());
            };
            if !f.rest.is_empty() {
                return Err(bad());
            }
            MosesCmd::Add { name, when, prompt }
        }
        Some("edit") => MosesCmd::Edit {
            id: one()?,
            name: f.name.clone(),
            when: f.when.clone(),
            prompt: f.prompt.clone(),
            enabled: f.enabled,
        },
        _ => return Err(bad()),
    };
    Ok(Command::Moses(cmd))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(args: &[&str]) -> Result<MosesCmd, ArgsError> {
        let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
        match parse(&args)? {
            Command::Moses(c) => Ok(c),
            _ => Err(ArgsError::Usage("")),
        }
    }

    #[test]
    fn le_os_pedidos() {
        assert_eq!(cmd(&["routine"]).unwrap(), MosesCmd::List);
        assert_eq!(
            cmd(&["routine", "show", "a"]).unwrap(),
            MosesCmd::Show("a".into())
        );
        assert_eq!(
            cmd(&[
                "routine",
                "add",
                "--name",
                "N",
                "--cron=0 9 * * *",
                "--prompt",
                "p"
            ])
            .unwrap(),
            MosesCmd::Add {
                name: "N".into(),
                when: WhenArg::Cron("0 9 * * *".into()),
                prompt: "p".into()
            }
        );
        assert_eq!(
            cmd(&[
                "routine",
                "edit",
                "a",
                "--disable",
                "--at",
                "2026-12-29 09:00"
            ])
            .unwrap(),
            MosesCmd::Edit {
                id: "a".into(),
                name: None,
                when: Some(WhenArg::At("2026-12-29 09:00".into())),
                prompt: None,
                enabled: Some(false)
            }
        );
        assert_eq!(
            cmd(&["routine", "run", "a", "--scheduled"]).unwrap(),
            MosesCmd::Run {
                id: "a".into(),
                scheduled: true
            }
        );
        for bad in [
            &["x"][..],
            &["routine", "add", "--name", "N"],
            &["routine", "show"],
            &["routine", "run", "a", "b"],
        ] {
            assert!(cmd(bad).is_err(), "{bad:?}");
        }
        assert!(matches!(
            cmd(&["routine", "add", "--bogus"]),
            Err(ArgsError::UnknownOption(_))
        ));
    }
}

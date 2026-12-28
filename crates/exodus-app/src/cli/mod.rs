//! O binário `exodus` como linha de comando: os argumentos e o protocolo
//! moram em `exodus_cli` (crates/exodus-cli); aqui o comando roda e fala
//! com gente (textos do catálogo) ou com máquina (`--json`). Sem
//! subcomando, abre a janela.

mod moses;
mod notes;
mod render;
mod run;
mod theme;
mod update;

pub use theme::SKILL;

use anyhow::{Result, bail};
use exodus_cli::args::{ArgsError, Cli};
use exodus_proto::Endpoint;

pub use run::run;

/// O que o `main` faz depois do comando.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Flow {
    /// Abre a janela.
    Window {
        /// `--endpoint` (`None` = socket local padrão).
        endpoint: Option<String>,
        /// `--session`.
        session: Option<String>,
    },
    /// Sai com este código: 0 deu certo, 1 falhou, 2 uso errado.
    Exit(u8),
}

/// A ajuda completa (`exodus help`): comandos e opções.
#[must_use]
pub fn help() -> &'static str {
    t!("cli.help")
}

/// Lê os argumentos; erro já em texto para o usuário.
pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Cli, String> {
    Cli::parse(args).map_err(|e| match e {
        ArgsError::NoValue(flag) => t!("cli.no_value", flag = flag),
        ArgsError::UnknownOption(o) => {
            format!(
                "{}\n{}",
                t!("cli.unknown_option", option = o),
                t!("cli.usage")
            )
        }
        ArgsError::UnknownCommand(c) => {
            format!(
                "{}\n{}",
                t!("cli.unknown_command", command = c),
                t!("cli.usage")
            )
        }
        ArgsError::Usage(u) => t!("cli.usage_of", usage = u),
        ArgsError::NotAFile(path) => t!("cli.not_a_file", path = path),
        ArgsError::BadParams => t!("cli.bad_params").to_owned(),
        ArgsError::UnknownAgent(a) => t!("cli.skill.unknown_agent", agent = a),
    })
}

/// Resolve o endereço do Rex.
pub fn endpoint(addr: Option<&str>) -> Result<Endpoint> {
    match addr {
        None => Endpoint::default_local().ok_or_else(|| anyhow::anyhow!(t!("cli.no_local_socket"))),
        Some(addr) => parse_endpoint(addr),
    }
}

/// `unix:///abs/rex.sock` ou um caminho absoluto puro.
pub fn parse_endpoint(addr: &str) -> Result<Endpoint> {
    if let Some(path) = addr.strip_prefix("unix://") {
        if !path.starts_with('/') {
            bail!("{}", t!("cli.unix_relative", addr = addr));
        }
        return Ok(Endpoint::Unix(path.into()));
    }
    if addr.starts_with('/') {
        return Ok(Endpoint::Unix(addr.into()));
    }
    if addr.starts_with("https://") {
        return Ok(Endpoint::Https(addr.to_owned()));
    }
    bail!("{}", t!("cli.unsupported", addr = addr))
}

/// Há tela para abrir a janela? Sem `WAYLAND_DISPLAY` nem `DISPLAY` (um
/// terminal do Rex, que sobe antes do login) o GPUI roda sem janela e
/// fica parado sem avisar; melhor dizer como abrir.
pub fn check_display(var: impl Fn(&str) -> Option<String>) -> Result<()> {
    let has = |k: &str| var(k).is_some_and(|v| !v.is_empty());
    if has("WAYLAND_DISPLAY") || has("DISPLAY") {
        return Ok(());
    }
    bail!("{}", t!("cli.no_display"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoint_unix_https_e_recusas() {
        assert_eq!(
            endpoint(Some("unix:///tmp/r.sock")).unwrap(),
            Endpoint::Unix("/tmp/r.sock".into())
        );
        assert_eq!(
            parse_endpoint("/tmp/r.sock").unwrap(),
            Endpoint::Unix("/tmp/r.sock".into())
        );
        assert!(parse_endpoint("unix:rex.sock").is_err());
        assert!(parse_endpoint("tcp://x").is_err());
    }

    #[test]
    fn erro_de_argumento_vira_texto() {
        let p = |v: &[&str]| parse(v.iter().map(|s| (*s).to_owned()));
        assert!(p(&["--nada"]).is_err());
        assert!(p(&["--session"]).is_err());
        assert!(p(&["status", "x"]).unwrap_err().contains("exodus status"));
    }

    #[test]
    fn sem_tela_avisa_em_vez_de_travar() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |k: &str| {
                pairs
                    .iter()
                    .find(|(n, _)| *n == k)
                    .map(|(_, v)| (*v).to_owned())
            }
        };
        assert!(check_display(env(&[])).is_err());
        assert!(check_display(env(&[("DISPLAY", "")])).is_err());
        assert!(check_display(env(&[("WAYLAND_DISPLAY", "wayland-0")])).is_ok());
        assert!(check_display(env(&[("DISPLAY", ":0")])).is_ok());
    }
}

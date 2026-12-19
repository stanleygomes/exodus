//! Linha de comando: `exodus [--endpoint <endereço>] [--session <id|rótulo>]`
//! ou `exodus --version` (instaladores comparam com a última release) ou
//! `exodus diff <antigo> <novo>` (abre o diff no Exodus aberto; ver
//! [`crate::ipc`]).

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use exodus_proto::Endpoint;

/// Opções do binário.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Args {
    /// Onde está o Rex. `None` = socket local padrão.
    pub endpoint: Option<String>,
    /// Sessão (ID ou rótulo). `None` = a primeira; sem nenhuma, cria uma.
    pub session: Option<String>,
    /// `--version`: só imprime a versão e sai (sem abrir a janela).
    pub version: bool,
    /// `diff <antigo> <novo>`: os dois arquivos, em caminho absoluto.
    pub diff: Option<(PathBuf, PathBuf)>,
    /// `help`, `--help` ou `-h`: só mostra a ajuda e sai.
    pub help: bool,
}

/// Ajuda curta (no idioma do sistema: a CLI roda antes do config).
#[must_use]
pub fn usage() -> &'static str {
    t!("cli.usage")
}

/// A ajuda completa (`exodus help`): comandos e opções.
#[must_use]
pub fn help() -> &'static str {
    t!("cli.help")
}

impl Args {
    /// Lê os argumentos (sem o nome do programa).
    pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Self> {
        let mut out = Self {
            endpoint: None,
            session: None,
            version: false,
            diff: None,
            help: false,
        };
        let mut it = args.into_iter().peekable();
        if it.peek().is_some_and(|a| a == "help") {
            out.help = true;
            return Ok(out);
        }
        if it.peek().is_some_and(|a| a == "diff") {
            it.next();
            let (Some(old), Some(new)) = (it.next(), it.next()) else {
                bail!("{}", t!("cli.diff_usage"));
            };
            out.diff = Some((file_arg(&old)?, file_arg(&new)?));
        }
        while let Some(arg) = it.next() {
            let (flag, inline) = match arg.split_once('=') {
                Some((f, v)) => (f.to_owned(), Some(v.to_owned())),
                None => (arg, None),
            };
            let mut value = || inline.clone().or_else(|| it.next());
            match flag.as_str() {
                "--endpoint" | "-e" => {
                    out.endpoint =
                        Some(value().with_context(|| t!("cli.no_value", flag = "--endpoint"))?)
                }
                "--session" | "-s" => {
                    out.session =
                        Some(value().with_context(|| t!("cli.no_value", flag = "--session"))?)
                }
                "--help" | "-h" => out.help = true,
                "--version" | "-V" => out.version = true,
                other => bail!("{}\n{}", t!("cli.unknown_option", option = other), usage()),
            }
        }
        Ok(out)
    }

    /// Resolve o endereço do Rex.
    pub fn endpoint(&self) -> Result<Endpoint> {
        match &self.endpoint {
            None => Endpoint::default_local().context(t!("cli.no_local_socket")),
            Some(addr) => parse_endpoint(addr),
        }
    }
}

/// Um arquivo do `diff`: precisa existir; vira caminho absoluto.
fn file_arg(arg: &str) -> Result<PathBuf> {
    let path = std::path::absolute(Path::new(arg))?;
    if !path.is_file() {
        bail!("{}", t!("cli.not_a_file", path = arg));
    }
    Ok(path)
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

    fn parse(v: &[&str]) -> Result<Args> {
        Args::parse(v.iter().map(|s| (*s).to_owned()))
    }

    #[test]
    fn le_endpoint_e_sessao() {
        let a = parse(&["--endpoint", "unix:///tmp/r.sock", "--session=dev"]).unwrap();
        assert_eq!(a.endpoint.as_deref(), Some("unix:///tmp/r.sock"));
        assert_eq!(a.session.as_deref(), Some("dev"));
        assert_eq!(a.endpoint().unwrap(), Endpoint::Unix("/tmp/r.sock".into()));
    }

    #[test]
    fn recusa_opcao_desconhecida_e_unix_relativo() {
        assert!(parse(&["--nada"]).is_err());
        assert!(parse(&["--session"]).is_err());
        assert!(parse_endpoint("unix:rex.sock").is_err());
    }

    #[test]
    fn diff_pede_dois_arquivos_que_existem() {
        let dir = std::env::temp_dir();
        let a = dir.join(format!("exodus-cli-a-{}", std::process::id()));
        std::fs::write(&a, "x").unwrap();
        let s = a.to_string_lossy().into_owned();
        let got = parse(&["diff", &s, &s]).unwrap().diff.unwrap();
        assert_eq!(got, (a.clone(), a.clone()));
        assert!(parse(&["diff", &s]).is_err());
        assert!(parse(&["diff", &s, "/nao/existe"]).is_err());
        let _ = std::fs::remove_file(a);
    }

    #[test]
    fn help_nas_tres_formas() {
        assert!(parse(&["help"]).unwrap().help);
        assert!(parse(&["--help"]).unwrap().help);
        assert!(parse(&["-h"]).unwrap().help);
        assert!(!parse(&[]).unwrap().help);
    }

    #[test]
    fn version_so_pede_a_versao() {
        assert!(parse(&["--version"]).unwrap().version);
        assert!(parse(&["-V"]).unwrap().version);
        assert!(!parse(&[]).unwrap().version);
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

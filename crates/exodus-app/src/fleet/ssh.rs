//! Host por SSH (dono, 2026-12-15): o endereço `usuario@maquina` (ou
//! `ssh://usuario@maquina[:porta]`) vira um túnel do socket do Rex remoto
//! para um socket local, aberto pelo `ssh` do sistema com a chave do
//! usuário (sem senha: `BatchMode`). O Rex do outro lado vê uma conexão
//! local, com acesso de dono; quem autentica é o SSH. O túnel morre junto
//! com a conexão e é refeito na reconexão.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use super::link::Problem;

/// Quanto esperar o socket local aparecer depois de abrir o túnel.
const OPEN_TIMEOUT: Duration = Duration::from_secs(15);

/// Onde o Rex escuta do outro lado (o padrão do Rex); sem o socket, sai 3.
const FIND_SOCKET: &str = r#"sh -c 'p="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/rex/server.sock"; test -S "$p" || exit 3; printf %s "$p"'"#;

/// Destino SSH de um endereço da lista.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// `usuario@maquina` ou `maquina` (o `~/.ssh/config` completa).
    pub dest: String,
    /// Porta, se o endereço disse.
    pub port: Option<u16>,
    /// O programa (`ssh`; os testes trocam por um de mentira).
    pub program: String,
}

impl Target {
    /// `ssh://dest[:porta]` ou `usuario@maquina` sem esquema. Outro
    /// endereço (HTTPS do tailnet) ou destino estranho = `None`.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        let raw = raw.trim();
        let rest = match raw.strip_prefix("ssh://") {
            Some(rest) => rest,
            None if !raw.contains("://") && raw.contains('@') => raw,
            None => return None,
        };
        let (dest, port) = match rest.rsplit_once(':') {
            Some((d, p)) => (d, Some(p.parse().ok()?)),
            None => (rest, None),
        };
        let ok = |c: char| c.is_ascii_alphanumeric() || "._-@".contains(c);
        if dest.is_empty() || dest.starts_with('-') || !dest.chars().all(ok) {
            return None;
        }
        Some(Self {
            dest: dest.to_owned(),
            port,
            program: "ssh".to_owned(), // no-i18n: programa
        })
    }

    /// Como aparece na tela (e em `last_good`).
    #[must_use]
    pub fn label(&self) -> String {
        match self.port {
            Some(p) => format!("ssh://{}:{p}", self.dest),
            None => format!("ssh://{}", self.dest),
        }
    }

    fn command(&self) -> Command {
        let mut cmd = Command::new(&self.program);
        cmd.args(["-o", "BatchMode=yes", "-o", "ConnectTimeout=10"]);
        if let Some(p) = self.port {
            cmd.args(["-p", &p.to_string()]);
        }
        cmd.stdin(Stdio::null());
        cmd
    }
}

/// O primeiro endereço SSH da lista.
#[must_use]
pub fn target(endpoints: &[String]) -> Option<Target> {
    endpoints.iter().find_map(|e| Target::parse(e))
}

/// Túnel aberto: o processo `ssh` e o socket local. Solto = fechado.
#[derive(Debug)]
pub struct Tunnel {
    child: Child,
    local: PathBuf,
}

impl Tunnel {
    /// O socket local que leva ao Rex remoto.
    #[must_use]
    pub fn local(&self) -> &Path {
        &self.local
    }
}

impl Drop for Tunnel {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.local);
    }
}

/// Acha o socket do Rex remoto e abre o túnel até ele em `local`.
/// Bloqueia (até uns 25 s): rode fora da thread da UI.
pub fn open(target: &Target, local: &Path) -> Result<Tunnel, Problem> {
    let remote = find_socket(target)?;
    if let Some(dir) = local.parent() {
        crate::private::dir(dir).map_err(|e| Problem::Other(e.to_string()))?;
    }
    let _ = std::fs::remove_file(local);
    let forward = format!("{}:{remote}", local.display());
    let mut cmd = target.command();
    cmd.args(["-N", "-T", "-o", "ExitOnForwardFailure=yes"])
        .args([
            "-o",
            "ServerAliveInterval=15",
            "-o",
            "ServerAliveCountMax=3",
        ])
        .args(["-o", "StreamLocalBindUnlink=yes", "-L", &forward, "--"])
        .arg(&target.dest)
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let child = cmd.spawn().map_err(|e| spawn_problem(&e))?;
    let mut tunnel = Tunnel {
        child,
        local: local.to_owned(),
    };
    wait_ready(&mut tunnel)?;
    Ok(tunnel)
}

/// Pasta dos sockets locais dos túneis.
const TUNNEL_DIR: &str = "exodus-ssh";

/// Onde pôr o socket local do host `id`: só do usuário, some no logout.
#[must_use]
pub fn local_socket(id: &str) -> PathBuf {
    let safe: String = id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    std::env::var_os("XDG_RUNTIME_DIR")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join(TUNNEL_DIR)
        .join(format!("{safe}.sock"))
}

/// O socket é a ponta local de um túnel ([`local_socket`]): o Rex do
/// outro lado é de outra máquina, e os arquivos daqui não existem lá.
#[must_use]
pub fn is_tunnel(socket: &Path) -> bool {
    socket.parent().is_some_and(|d| d.ends_with(TUNNEL_DIR))
}

fn find_socket(target: &Target) -> Result<String, Problem> {
    let mut cmd = target.command();
    cmd.arg("--").arg(&target.dest).arg(FIND_SOCKET);
    let out = cmd.output().map_err(|e| spawn_problem(&e))?;
    if out.status.code() == Some(3) {
        return Err(Problem::Other(t!("host.problem.ssh_no_rex").to_owned()));
    }
    if !out.status.success() {
        return Err(ssh_problem(&String::from_utf8_lossy(&out.stderr)));
    }
    let path = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    if path.starts_with('/') {
        Ok(path)
    } else {
        Err(Problem::Other(t!("host.problem.ssh_no_rex").to_owned()))
    }
}

fn wait_ready(tunnel: &mut Tunnel) -> Result<(), Problem> {
    let started = Instant::now();
    while started.elapsed() < OPEN_TIMEOUT {
        if tunnel.local.exists() {
            return Ok(());
        }
        if let Ok(Some(_)) = tunnel.child.try_wait() {
            let mut err = String::new();
            if let Some(mut s) = tunnel.child.stderr.take() {
                let _ = s.read_to_string(&mut err);
            }
            return Err(ssh_problem(&err));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Err(Problem::Down)
}

fn spawn_problem(e: &std::io::Error) -> Problem {
    if e.kind() == std::io::ErrorKind::NotFound {
        Problem::Other(t!("host.problem.ssh_missing").to_owned())
    } else {
        Problem::Other(e.to_string())
    }
}

// no-i18n: o que o `ssh` escreve no stderr (comparado, não mostrado).
const AUTH: &[&str] = &["permission denied", "host key verification failed"];
// no-i18n: idem.
const UNRESOLVED: &[&str] = &["could not resolve hostname"];
// no-i18n: idem.
const DOWN: &[&str] = &["connection refused", "timed out", "no route to host"];

/// O erro do `ssh` (stderr) em texto curto.
fn ssh_problem(stderr: &str) -> Problem {
    let s = stderr.to_ascii_lowercase();
    let says = |list: &[&str]| list.iter().any(|m| s.contains(m));
    if says(AUTH) {
        Problem::Other(t!("host.problem.ssh_auth").to_owned())
    } else if says(UNRESOLVED) {
        Problem::Unresolved
    } else if says(DOWN) {
        Problem::Down
    } else {
        let line = stderr.lines().map(str::trim).find(|l| !l.is_empty());
        Problem::Other(line.map_or_else(|| t!("host.problem.down").to_owned(), str::to_owned))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(dest: &str, port: Option<u16>) -> Option<Target> {
        Some(Target {
            dest: dest.to_owned(),
            port,
            program: "ssh".to_owned(),
        })
    }

    #[test]
    fn le_os_jeitos_de_escrever() {
        assert_eq!(Target::parse("solomon@arkflix"), t("solomon@arkflix", None));
        assert_eq!(Target::parse(" ssh://arkflix "), t("arkflix", None));
        assert_eq!(
            Target::parse("ssh://u@h.lan:2222"),
            t("u@h.lan", Some(2222))
        );
    }

    #[test]
    fn https_e_lixo_nao_sao_ssh() {
        assert_eq!(Target::parse("rex-1.tailfdf789.ts.net"), None);
        assert_eq!(Target::parse("https://u@h"), None);
        assert_eq!(Target::parse("ssh://-oProxyCommand=x"), None);
        assert_eq!(Target::parse("ssh://u@h;rm"), None);
        assert_eq!(Target::parse("ssh://h:porta"), None);
        assert_eq!(Target::parse("ssh://"), None);
    }

    #[test]
    fn primeiro_ssh_da_lista() {
        let list = ["rex.example.ts.net".to_owned(), "eu@casa".to_owned()];
        assert_eq!(target(&list), t("eu@casa", None));
    }

    #[test]
    fn erros_do_ssh_viram_texto_curto() {
        assert_eq!(
            ssh_problem("ssh: Could not resolve hostname x"),
            Problem::Unresolved
        );
        assert_eq!(
            ssh_problem("connect to host x port 22: Connection refused"),
            Problem::Down
        );
        assert!(matches!(
            ssh_problem("u@h: Permission denied (publickey)."),
            Problem::Other(_)
        ));
    }

    #[test]
    fn socket_local_tem_nome_seguro() {
        let p = local_socket("host:01a2/../x");
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(name, "host-01a2----x.sock");
        assert!(p.parent().unwrap().ends_with("exodus-ssh"));
        assert!(is_tunnel(&p));
        assert!(!is_tunnel(Path::new("/run/user/1000/rex/server.sock")));
    }
}

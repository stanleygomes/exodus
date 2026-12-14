//! Modo invisível (dono, 2026-12-14): numa máquina sem o Rex rodando
//! (sem serviço, sem Tailscale), o Exodus sobe um server local sozinho
//! com `rex server start`, o mesmo que a CLI do Rex faz (`--autostart`).
//! O server fica em segundo plano depois que a janela fecha: as sessões
//! sobrevivem, como com o serviço. Só para o endereço padrão; um
//! `--endpoint` explícito nunca sobe nada.

use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use exodus_proto::Endpoint;

/// Quanto esperar o socket aparecer depois de subir o server.
const WAIT: Duration = Duration::from_secs(5);
const STEP: Duration = Duration::from_millis(50);

/// O que aconteceu com o server local.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Local {
    /// Já tinha um no ar.
    Running,
    /// Não tinha; subimos e ele respondeu.
    Started,
    /// Não tinha e não subiu (sem `rex` no `PATH`, ou não respondeu): a
    /// janela mostra o erro de conexão de sempre.
    Missing,
}

/// Garante um Rex no socket padrão, subindo com `rex server start` se
/// preciso. Outro endereço passa direto ([`Local::Running`]).
#[must_use]
pub fn ensure_local(endpoint: &Endpoint) -> Local {
    let Endpoint::Unix(sock) = endpoint else {
        return Local::Running;
    };
    if Endpoint::default_local().as_ref() != Some(endpoint) {
        return Local::Running;
    }
    ensure(sock, start_rex, WAIT)
}

/// O miolo, com o "subir" trocável (teste sem `rex` de verdade).
pub fn ensure(sock: &Path, start: impl FnOnce() -> bool, wait: Duration) -> Local {
    if answers(sock) {
        return Local::Running;
    }
    tracing::info!(socket = %sock.display(), "sem Rex local; subindo um");
    if !start() {
        return Local::Missing;
    }
    let until = Instant::now() + wait;
    while Instant::now() < until {
        if answers(sock) {
            return Local::Started;
        }
        std::thread::sleep(STEP);
    }
    Local::Missing
}

fn answers(sock: &Path) -> bool {
    UnixStream::connect(sock).is_ok()
}

/// `rex server start`: servidor que fica no ar, desacoplado do Exodus. Sem
/// `REX_BLOCK`/`REX_SESSION`, que só valem dentro de um terminal do Rex.
fn start_rex() -> bool {
    let status = Command::new("rex")
        .args(["server", "start"])
        .env_remove("REX_BLOCK")
        .env_remove("REX_SESSION")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let ok = status.as_ref().is_ok_and(std::process::ExitStatus::success);
    if !ok {
        tracing::warn!(?status, "rex server start falhou (rex no PATH?)");
    }
    ok
}

#[cfg(test)]
mod tests {
    use std::os::unix::net::UnixListener;

    use super::*;

    fn dir() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    #[test]
    fn com_server_rodando_nao_sobe_nada() {
        let d = dir();
        let sock = d.path().join("rex.sock");
        let _l = UnixListener::bind(&sock).unwrap();
        let got = ensure(&sock, || panic!("não devia subir"), WAIT);
        assert_eq!(got, Local::Running);
    }

    #[test]
    fn sem_server_sobe_e_espera_responder() {
        let d = dir();
        let sock = d.path().join("rex.sock");
        let mut keep = None;
        let got = ensure(
            &sock,
            || {
                keep = UnixListener::bind(&sock).ok();
                keep.is_some()
            },
            WAIT,
        );
        assert_eq!(got, Local::Started);
    }

    #[test]
    fn sem_rex_ou_sem_resposta_fica_o_erro_de_sempre() {
        let d = dir();
        let sock = d.path().join("rex.sock");
        assert_eq!(ensure(&sock, || false, WAIT), Local::Missing);
        let short = Duration::from_millis(120);
        assert_eq!(ensure(&sock, || true, short), Local::Missing);
    }

    #[test]
    fn endereco_explicito_nunca_sobe_nada() {
        let e = Endpoint::Https("https://exemplo.invalid".to_owned());
        assert_eq!(ensure_local(&e), Local::Running);
        let e = Endpoint::Unix("/nao/existe/rex.sock".into());
        assert_eq!(ensure_local(&e), Local::Running);
    }
}

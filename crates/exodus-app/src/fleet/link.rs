//! Estado da conexão com um host remoto, sem rede: o erro do proto vira um
//! [`Problem`] com texto humano, e [`Retry`] diz quando tentar de novo e o
//! que o cabeçalho do host mostra.

use std::time::Duration;

use exodus_proto::Error;

use crate::workspace::HostStatus;

/// Por que o host não conectou, do jeito que a lateral explica.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// 401/403: a identidade do Tailscale não passa nas regras do host.
    Unauthorized,
    /// O handshake TLS falhou (certificado não confiável ou de outro nome).
    Certificate,
    /// Ninguém atende: recusado, tempo esgotado ou conexão caiu.
    Down,
    /// O nome não resolve (Tailscale desligado, MagicDNS fora).
    Unresolved,
    /// Endereço `*.ts.net` numa máquina sem Tailscale instalado.
    NoTailscale,
    /// Client e server sem revisão de API em comum.
    Incompatible,
    /// Endereço que não dá para usar (`https://` com caminho, esquema
    /// desconhecido).
    BadAddress(String),
    /// Qualquer outra coisa (texto do erro).
    Other(String),
}

impl Problem {
    /// Classifica um erro de conexão.
    #[must_use]
    pub fn from_error(e: &Error) -> Self {
        match e {
            Error::Unauthorized { .. } => Self::Unauthorized,
            Error::Tls(_) => Self::Certificate,
            Error::Refused(_)
            | Error::TimedOut(_)
            | Error::Io(_)
            | Error::Disconnected
            | Error::Closed { .. } => Self::Down,
            Error::Dns { host, .. } if is_tailnet(host) && !tailscale_installed() => {
                Self::NoTailscale
            }
            Error::Dns { .. } => Self::Unresolved,
            Error::Incompatible(_) => Self::Incompatible,
            Error::InvalidUrl(why) => Self::BadAddress(why.clone()),
            other => Self::Other(other.to_string()),
        }
    }

    /// Texto curto para o cabeçalho do host.
    #[must_use]
    pub fn human(&self) -> String {
        match self {
            Self::Unauthorized => t!("host.problem.unauthorized").to_owned(),
            Self::Certificate => t!("host.problem.certificate").to_owned(),
            Self::Down => t!("host.problem.down").to_owned(),
            Self::Unresolved => t!("host.problem.unresolved").to_owned(),
            Self::NoTailscale => t!("host.problem.no_tailscale").to_owned(),
            Self::Incompatible => t!("host.problem.incompatible").to_owned(),
            Self::BadAddress(why) => t!("host.problem.bad_address", reason = why),
            Self::Other(why) => why.clone(),
        }
    }

    /// Resolver sozinho é improvável (regra do tailnet, certificado,
    /// versão, endereço): mostra como erro e tenta de novo bem devagar.
    #[must_use]
    pub const fn is_lasting(&self) -> bool {
        matches!(
            self,
            Self::Unauthorized | Self::Certificate | Self::Incompatible | Self::BadAddress(_)
        )
    }

    /// Entre as falhas dos vários endereços, a que diz mais: um host que
    /// respondeu (mesmo recusando) explica melhor que um que não atendeu.
    #[must_use]
    pub const fn weight(&self) -> u8 {
        match self {
            Self::Incompatible => 6,
            Self::Unauthorized => 5,
            Self::Certificate => 4,
            Self::Other(_) => 3,
            Self::Down => 2,
            Self::Unresolved | Self::NoTailscale => 1,
            Self::BadAddress(_) => 0,
        }
    }
}

/// Nome do MagicDNS do Tailscale (`*.ts.net`).
fn is_tailnet(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    host.ends_with(".ts.net")
}

/// Há Tailscale nesta máquina: o socket do daemon ou o binário no PATH.
fn tailscale_installed() -> bool {
    let socket = [
        "/var/run/tailscale/tailscaled.sock",
        "/run/tailscale/tailscaled.sock",
    ];
    if socket.iter().any(|p| std::path::Path::new(p).exists()) {
        return true;
    }
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join("tailscale").is_file()))
}

/// Espera entre tentativas para problema que dura.
pub const LASTING_RETRY: Duration = Duration::from_secs(60);

/// Esperas para host fora do ar: 2, 4, 8, 16, 30 e depois 60 s.
const DOWN_STEPS: [u64; 6] = [2, 4, 8, 16, 30, 60];

/// Tentativas seguidas que falharam e a espera da próxima.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Retry {
    failures: u32,
}

impl Retry {
    /// Conectou: zera.
    pub fn succeeded(&mut self) {
        self.failures = 0;
    }

    /// Falhas seguidas até agora.
    #[must_use]
    pub const fn failures(&self) -> u32 {
        self.failures
    }

    /// Mais uma falha: o estado a mostrar e quanto esperar.
    pub fn failed(&mut self, problem: &Problem) -> (HostStatus, Duration) {
        let wait = if problem.is_lasting() {
            LASTING_RETRY
        } else {
            let i = (self.failures as usize).min(DOWN_STEPS.len() - 1);
            Duration::from_secs(DOWN_STEPS[i])
        };
        self.failures = self.failures.saturating_add(1);
        let status = if problem.is_lasting() {
            HostStatus::Error(problem.human())
        } else {
            HostStatus::Offline(t!(
                "host.retry_in",
                problem = problem.human(),
                seconds = wait.as_secs()
            ))
        };
        (status, wait)
    }
}

/// Texto no idioma da interface para um erro de conexão de qualquer camada (o
/// `Display` do proto é em inglês): sessão sumida, problema conhecido ou,
/// em último caso, o detalhe técnico depois de "erro do Rex".
#[must_use]
pub fn human_error(e: &anyhow::Error) -> String {
    if let Some(gone) = e
        .chain()
        .find_map(|c| c.downcast_ref::<crate::connection::Gone>())
    {
        return gone.to_string();
    }
    if crate::connection::is_gone(e) {
        return t!("error.gone").to_owned();
    }
    match e.chain().find_map(|c| c.downcast_ref::<Error>()) {
        Some(err) => match Problem::from_error(err) {
            Problem::Other(why) => t!("host.problem.rex", reason = why),
            known => known.human(),
        },
        None => format!("{e:#}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn erro_de_qualquer_camada_vira_texto_humano() {
        let refused = anyhow::Error::new(Error::Refused("/tmp/rex.sock".into())).context("x");
        assert_eq!(human_error(&refused), t!("host.problem.down"));
        let lost = anyhow::Error::new(Error::Disconnected);
        assert_eq!(human_error(&lost), t!("host.problem.down"));
        let gone = anyhow::Error::new(crate::connection::Gone("a sessão não tem terminal".into()));
        assert_eq!(human_error(&gone), "a sessão não tem terminal");
        let other = anyhow::Error::new(Error::Protocol("bad frame".into()));
        assert_eq!(
            human_error(&other),
            "erro do Rex (protocol error: bad frame)"
        );
    }

    #[test]
    fn erros_do_proto_viram_texto_humano() {
        let cases = [
            (
                Error::Unauthorized {
                    status: 403,
                    message: "x".into(),
                },
                t!("host.problem.unauthorized"),
            ),
            (
                Error::Tls("bad cert".into()),
                t!("host.problem.certificate"),
            ),
            (Error::Refused("h".into()), t!("host.problem.down")),
            (Error::TimedOut("connect"), t!("host.problem.down")),
            (
                Error::Incompatible("old".into()),
                t!("host.problem.incompatible"),
            ),
        ];
        for (e, text) in cases {
            assert_eq!(Problem::from_error(&e).human(), text, "{e}");
        }
        let dns = Error::Dns {
            host: "h".into(),
            source: std::io::Error::other("x"),
        };
        assert_eq!(Problem::from_error(&dns), Problem::Unresolved);
    }

    #[test]
    fn ts_net_sem_tailscale_diz_que_falta_instalar() {
        assert!(is_tailnet("rex.example.ts.net"));
        assert!(is_tailnet("REX.Example.TS.NET."));
        assert!(!is_tailnet("example.com"));
        let dns = Error::Dns {
            host: "rex.example.ts.net".into(),
            source: std::io::Error::other("x"),
        };
        let want = if tailscale_installed() {
            Problem::Unresolved
        } else {
            Problem::NoTailscale
        };
        assert_eq!(Problem::from_error(&dns), want);
        assert_eq!(
            Problem::NoTailscale.human(),
            t!("host.problem.no_tailscale")
        );
    }

    #[test]
    fn fora_do_ar_espaca_as_tentativas_e_para_em_60_s() {
        let mut r = Retry::default();
        let waits: Vec<u64> = (0..8)
            .map(|_| r.failed(&Problem::Down).1.as_secs())
            .collect();
        assert_eq!(waits, [2, 4, 8, 16, 30, 60, 60, 60]);
        let (status, _) = Retry::default().failed(&Problem::Down);
        assert_eq!(
            status,
            HostStatus::Offline("host fora do ar · nova tentativa em 2 s".into())
        );
        r.succeeded();
        assert_eq!(r.failed(&Problem::Down).1.as_secs(), 2);
    }

    #[test]
    fn problema_que_dura_vira_erro_e_tenta_devagar() {
        let mut r = Retry::default();
        let (status, wait) = r.failed(&Problem::Unauthorized);
        assert_eq!(
            status,
            HostStatus::Error(t!("host.problem.unauthorized").into())
        );
        assert_eq!(wait, LASTING_RETRY);
        assert_eq!(r.failures(), 1);
    }

    #[test]
    fn o_erro_que_explica_mais_vence() {
        let mut all = [Problem::Down, Problem::Unauthorized, Problem::Unresolved];
        all.sort_by_key(Problem::weight);
        assert_eq!(all.last(), Some(&Problem::Unauthorized));
    }
}

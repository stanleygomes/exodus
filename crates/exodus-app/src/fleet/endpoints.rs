//! Os endereços de um host (`endpoints` da lista do Rex) viram URLs
//! `https://` e são tentados em ordem: vale o primeiro que responder.
//!
//! HTTPS do tailnet (PLAN §9): `rex.example.ts.net` vira
//! `https://rex.example.ts.net`, `name:8443` vira `https://name:8443`.
//! `usuario@maquina` e `ssh://` são do túnel SSH (`ssh.rs`), tentado
//! depois dos HTTPS. `unix://` e outros esquemas são ignorados.

use std::path::PathBuf;

use exodus_proto::{Control, Endpoint};

use super::link::Problem;
use super::ssh::{self, Target, Tunnel};
use crate::connection::client_info;

/// URLs `https://` dos endereços, na ordem, sem repetir.
#[must_use]
pub fn candidates(endpoints: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in endpoints {
        let Some(url) = to_url(raw.trim()) else {
            continue;
        };
        if !out.contains(&url) {
            out.push(url);
        }
    }
    out
}

fn to_url(raw: &str) -> Option<String> {
    if raw.is_empty() {
        return None;
    }
    if let Some(rest) = raw.strip_prefix("wss://") {
        return Some(format!("https://{rest}"));
    }
    if raw.starts_with("https://") {
        return Some(raw.to_owned());
    }
    if raw.contains("://") || raw.contains('@') {
        return None;
    }
    Some(format!("https://{raw}"))
}

/// O `Endpoint` de uma URL; com `ca`, confia só nela (testes, CA privada).
#[must_use]
pub fn endpoint(url: &str, ca: Option<&[u8]>) -> Endpoint {
    match ca {
        Some(der) => Endpoint::HttpsWithCa {
            url: url.to_owned(),
            ca_der: der.to_vec(),
        },
        None => Endpoint::Https(url.to_owned()),
    }
}

/// `candidates` começando pela que funcionou da última vez.
#[must_use]
pub fn ordered(urls: &[String], last_good: Option<&str>) -> Vec<String> {
    let mut out = urls.to_vec();
    if let Some(pos) = last_good.and_then(|g| out.iter().position(|u| u == g)) {
        let good = out.remove(pos);
        out.insert(0, good);
    }
    out
}

/// Das falhas de cada endereço, a que mais explica (sem endereço nenhum,
/// "endereço inválido").
#[must_use]
pub fn pick_problem(problems: Vec<Problem>) -> Problem {
    problems
        .into_iter()
        .max_by_key(Problem::weight)
        .unwrap_or_else(|| Problem::BadAddress(t!("host.error.no_https").to_owned()))
}

/// Uma conexão que deu certo e por qual URL.
pub struct Connected {
    /// O control.
    pub control: Control,
    /// A URL que respondeu (`ssh://…` pelo túnel).
    pub url: String,
    /// O túnel SSH, se foi por ele: vive enquanto a conexão viver.
    pub tunnel: Option<Tunnel>,
}

/// Os HTTPS em ordem e, se nenhum funcionou, o túnel SSH (`target` e o socket
/// local dele).
pub async fn connect_remote(
    urls: Vec<String>,
    ssh: Option<(Target, PathBuf)>,
    token: Option<String>,
) -> Result<Connected, Problem> {
    let https = if urls.is_empty() {
        None
    } else {
        match connect_first(urls, None, token.clone()).await {
            Ok(done) => return Ok(done),
            Err(p) => Some(p),
        }
    };
    let Some((target, local)) = ssh else {
        return Err(https.unwrap_or_else(|| pick_problem(Vec::new())));
    };
    match connect_ssh(target, local, token).await {
        Ok(done) => Ok(done),
        Err(p) => Err(pick_problem(https.into_iter().chain([p]).collect())),
    }
}

/// Abre o túnel numa thread (o `ssh` bloqueia) e conecta pelo socket.
async fn connect_ssh(
    target: Target,
    local: PathBuf,
    token: Option<String>,
) -> Result<Connected, Problem> {
    let (tx, rx) = async_channel::bounded(1);
    let label = target.label();
    std::thread::spawn(move || {
        let _ = tx.send_blocking(ssh::open(&target, &local));
    });
    let tunnel = rx.recv().await.map_err(|_| Problem::Down)??;
    let endpoint = Endpoint::Unix(tunnel.local().to_owned());
    match Control::connect_async(endpoint, client_info(), token).await {
        Ok(control) => Ok(Connected {
            control,
            url: label,
            tunnel: Some(tunnel),
        }),
        Err(e) => Err(Problem::from_error(&e)),
    }
}

/// Tenta cada URL em ordem (com o token de reconexão, se houver: vale para
/// qualquer endereço do mesmo server) e devolve o primeiro control.
pub async fn connect_first(
    urls: Vec<String>,
    ca: Option<Vec<u8>>,
    token: Option<String>,
) -> Result<Connected, Problem> {
    let mut problems = Vec::new();
    for url in urls {
        let target = endpoint(&url, ca.as_deref());
        match Control::connect_async(target, client_info(), token.clone()).await {
            Ok(control) => {
                return Ok(Connected {
                    control,
                    url,
                    tunnel: None,
                });
            }
            Err(e) => {
                tracing::debug!(%url, error = %e, "endereço do host falhou");
                problems.push(Problem::from_error(&e));
            }
        }
    }
    Err(pick_problem(problems))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| (*x).to_owned()).collect()
    }

    #[test]
    fn enderecos_viram_https_na_ordem_sem_repetir() {
        let got = candidates(&s(&[
            "rex.example.ts.net",
            " https://rex.example.ts.net ",
            "100.64.0.2:8443",
            "unix:///run/rex.sock",
            "http://plain.example.ts.net",
            "wss://studio.example.ts.net",
            "",
        ]));
        assert_eq!(
            got,
            s(&[
                "https://rex.example.ts.net",
                "https://100.64.0.2:8443",
                "https://studio.example.ts.net",
            ])
        );
    }

    #[test]
    fn o_que_funcionou_vai_primeiro() {
        let urls = s(&["https://a.example.ts.net", "https://b.example.ts.net"]);
        assert_eq!(ordered(&urls, Some("https://b.example.ts.net"))[0], urls[1]);
        assert_eq!(ordered(&urls, Some("https://gone.example.ts.net")), urls);
        assert_eq!(ordered(&urls, None), urls);
    }

    #[test]
    fn ca_de_teste_troca_o_tipo_do_endpoint() {
        let url = "https://localhost:1";
        assert_eq!(endpoint(url, None), Endpoint::Https(url.into()));
        assert!(matches!(
            endpoint(url, Some(&[1, 2])),
            Endpoint::HttpsWithCa { ca_der, .. } if ca_der == [1, 2]
        ));
    }

    #[test]
    fn sem_endereco_ou_todos_falhando_explica() {
        assert!(matches!(pick_problem(Vec::new()), Problem::BadAddress(_)));
        let got = pick_problem(vec![
            Problem::Unresolved,
            Problem::Down,
            Problem::Certificate,
        ]);
        assert_eq!(got, Problem::Certificate);
    }

    #[test]
    fn endereco_que_nao_conecta_devolve_o_problema() {
        // Porta 1 no loopback: recusado na hora, sem rede de verdade.
        let got = pollster::block_on(connect_first(s(&["https://127.0.0.1:1"]), None, None));
        assert_eq!(got.err(), Some(Problem::Down));
        let none = pollster::block_on(connect_first(Vec::new(), None, None));
        assert!(matches!(none.err(), Some(Problem::BadAddress(_))));
    }
}

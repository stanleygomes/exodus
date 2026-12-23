//! Pergunta ao GitHub se há versão nova (`curl`, bloqueia: rode numa
//! thread de fundo). Serve ao aviso periódico e ao "Verificar" do Sobre.
//!
//! Quem roda uma pré-release olha a lista com as pré-releases (a beta
//! seguinte); quem roda uma versão final, só o `latest`.

use exodus_core::update::{self, Release};

/// A versão que roda.
pub(crate) const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// O que a checagem achou.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Check {
    /// Há uma versão mais nova que a que roda.
    Newer(Release),
    /// A que roda é a mais nova.
    UpToDate,
    /// Sem rede, sem `curl` ou o GitHub recusou.
    Failed,
}

/// Troca o endereço (testes: um JSON local, `file://`).
pub(crate) const URL_ENV: &str = "EXODUS_UPDATE_URL";

/// Checa agora.
pub(crate) fn check() -> Check {
    let url = std::env::var(URL_ENV).ok();
    let pre = update::is_prerelease(CURRENT);
    let default = if pre {
        update::RELEASES_URL
    } else {
        update::LATEST_URL
    };
    let Some(json) = fetch(url.as_deref().unwrap_or(default)) else {
        return Check::Failed;
    };
    let found = update::parse_latest(&json).or_else(|| update::parse_releases(&json, pre));
    match found {
        Some(r) if update::is_newer(&r.version, CURRENT) => Check::Newer(r),
        _ => Check::UpToDate,
    }
}

/// Baixa o JSON (falha de rede = `None`).
pub(crate) fn fetch(url: &str) -> Option<String> {
    let out = std::process::Command::new("curl")
        .args(["-fsSL", "-m", "20", "--proto", "=https,file"])
        // no-i18n: cabeçalho HTTP
        .args(["-H", "Accept: application/vnd.github+json", url])
        .output();
    match out {
        Ok(out) if out.status.success() => Some(String::from_utf8_lossy(&out.stdout).into_owned()),
        Ok(_) => None,
        Err(e) => {
            tracing::debug!(error = %e, "curl indisponível para checar versão");
            None
        }
    }
}

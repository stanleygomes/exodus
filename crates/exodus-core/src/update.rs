//! Versão nova do Exodus: ler a última release do GitHub, comparar com a
//! versão que roda, saber se dá para atualizar pelo instalador de uma
//! linha e lembrar o que já foi avisado ou dispensado.
//!
//! Sem rede aqui: o app baixa o JSON (`curl`) e passa o texto.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// API da última release (sem rascunhos nem pré-releases).
pub const LATEST_URL: &str = "https://api.github.com/repos/stanleygomes/exodus/releases/latest";

/// O instalador de uma linha (baixa a última release em `~/.local`).
pub const INSTALL_COMMAND: &str =
    "curl -fsSL https://raw.githubusercontent.com/stanleygomes/exodus/master/bin/get.sh | bash";

/// Uma release publicada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// Versão sem o `v` (`1.2.3`).
    pub version: String,
    /// Página da release no GitHub (as novidades).
    pub notes_url: String,
}

#[derive(Deserialize)]
struct Latest {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
}

/// Lê o JSON do `releases/latest`; `None` se não for uma release final
/// com versão `X.Y.Z`.
#[must_use]
pub fn parse_latest(json: &str) -> Option<Release> {
    let latest: Latest = serde_json::from_str(json).ok()?;
    if latest.draft || latest.prerelease || !latest.html_url.starts_with("https://") {
        return None;
    }
    let version = latest.tag_name.trim_start_matches('v').to_owned();
    triple(&version)?;
    Some(Release {
        version,
        notes_url: latest.html_url,
    })
}

/// `candidate` é mais nova que `current`? Versões fora do formato
/// `X.Y.Z` nunca são.
#[must_use]
pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (triple(candidate), triple(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

fn triple(v: &str) -> Option<(u64, u64, u64)> {
    let mut parts = v.trim_start_matches('v').split('.');
    let mut next = || parts.next()?.parse::<u64>().ok();
    let t = (next()?, next()?, next()?);
    parts.next().is_none().then_some(t)
}

/// Como o Exodus foi instalado, para saber como atualizar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Install {
    /// Pelo instalador de uma linha (ou `make install`) em `~/.local`:
    /// roda o [`INSTALL_COMMAND`] de novo.
    OneLine,
    /// `.deb`, AppImage ou outro lugar: abre a página da release.
    Other,
}

/// Pelo caminho do binário: dentro de `~/.local` e fora de AppImage é
/// o instalador de uma linha.
#[must_use]
pub fn install_kind(exe: &Path, home: &Path, appimage: bool) -> Install {
    if !appimage && exe.starts_with(home.join(".local")) {
        Install::OneLine
    } else {
        Install::Other
    }
}

/// O que já foi avisado (`update.json` na pasta de estado).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seen {
    /// Versão que já ganhou notificação do sistema.
    #[serde(default)]
    pub notified: Option<String>,
    /// Versão cujo aviso da lateral foi fechado no `×`.
    #[serde(default)]
    pub dismissed: Option<String>,
}

impl Seen {
    /// O arquivo, em `state_dir`.
    #[must_use]
    pub fn path(state_dir: &Path) -> PathBuf {
        state_dir.join("update.json")
    }

    /// Lê; ausente ou estragado = nada visto.
    #[must_use]
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    /// Grava (cria a pasta se faltar).
    ///
    /// # Errors
    /// Falha de escrita do arquivo.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = serde_json::to_string(self).map_err(std::io::Error::other)?;
        std::fs::write(path, text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const JSON: &str = r#"{"tag_name":"v1.4.0","html_url":"https://github.com/stanleygomes/exodus/releases/tag/v1.4.0","draft":false,"prerelease":false,"assets":[]}"#;

    #[test]
    fn reads_the_latest_release() {
        let r = parse_latest(JSON);
        assert_eq!(
            r,
            Some(Release {
                version: "1.4.0".into(),
                notes_url: "https://github.com/stanleygomes/exodus/releases/tag/v1.4.0".into(),
            })
        );
    }

    #[test]
    fn ignores_drafts_prereleases_and_junk() {
        assert_eq!(
            parse_latest(&JSON.replace("\"draft\":false", "\"draft\":true")),
            None
        );
        assert_eq!(
            parse_latest(&JSON.replace("\"prerelease\":false", "\"prerelease\":true")),
            None
        );
        assert_eq!(parse_latest(&JSON.replace("v1.4.0\"", "nightly\"")), None);
        assert_eq!(parse_latest(r#"{"message":"Not Found"}"#), None);
        assert_eq!(parse_latest("<html>"), None);
        assert_eq!(
            parse_latest(&JSON.replace("https://github", "javascript://x")),
            None
        );
    }

    #[test]
    fn compares_versions_numerically() {
        assert!(is_newer("1.4.0", "1.3.9"));
        assert!(is_newer("v0.10.0", "0.9.1"));
        assert!(is_newer("2.0.0", "1.99.99"));
        assert!(!is_newer("1.4.0", "1.4.0"));
        assert!(!is_newer("1.3.0", "1.4.0"));
        assert!(!is_newer("1.4", "1.3.0"));
        assert!(!is_newer("1.4.0.1", "1.3.0"));
        assert!(!is_newer("1.4.0", "dev"));
    }

    #[test]
    fn one_line_install_lives_in_local() {
        let home = Path::new("/home/davi");
        let local = Path::new("/home/davi/.local/bin/exodus");
        assert_eq!(install_kind(local, home, false), Install::OneLine);
        assert_eq!(install_kind(local, home, true), Install::Other);
        assert_eq!(
            install_kind(Path::new("/usr/bin/exodus"), home, false),
            Install::Other
        );
        assert_eq!(
            install_kind(Path::new("/home/davi/.localx/exodus"), home, false),
            Install::Other
        );
    }

    #[test]
    fn seen_round_trips_and_survives_junk() -> std::io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = Seen::path(&dir.path().join("state"));
        assert_eq!(Seen::load(&path), Seen::default());
        let seen = Seen {
            notified: Some("1.4.0".into()),
            dismissed: None,
        };
        seen.save(&path)?;
        assert_eq!(Seen::load(&path), seen);
        std::fs::write(&path, "{")?;
        assert_eq!(Seen::load(&path), Seen::default());
        Ok(())
    }
}

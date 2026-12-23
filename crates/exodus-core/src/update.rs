//! Versão nova do Exodus: ler a última release do GitHub, comparar com a
//! versão que roda, saber se dá para atualizar pelo instalador de uma
//! linha e lembrar o que já foi avisado ou dispensado.
//!
//! Sem rede aqui: o app baixa o JSON (`curl`) e passa o texto.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// API da última release (sem rascunhos nem pré-releases).
pub const LATEST_URL: &str = "https://api.github.com/repos/stanleygomes/exodus/releases/latest";

/// Lista das releases, pré-releases inclusas (quem roda uma beta quer
/// saber da próxima beta; o `latest` só dá versões finais).
pub const RELEASES_URL: &str =
    "https://api.github.com/repos/stanleygomes/exodus/releases?per_page=30";

/// O instalador de uma linha (baixa a última release em `~/.local`).
pub const INSTALL_COMMAND: &str =
    "curl -fsSL https://raw.githubusercontent.com/stanleygomes/exodus/master/bin/get.sh | bash";

/// O [`INSTALL_COMMAND`] pedindo a `version` (`1.0.0-beta.4`), também
/// pré-release. Só aceita versão válida; senão, o comando sem versão.
#[must_use]
pub fn install_command(version: &str) -> String {
    let Some(base) = INSTALL_COMMAND.strip_suffix("| bash") else {
        return INSTALL_COMMAND.to_owned();
    };
    match Version::parse(version) {
        Some(_) => format!(
            "{base}| EXODUS_VERSION=v{} bash",
            version.trim_start_matches('v')
        ),
        None => INSTALL_COMMAND.to_owned(),
    }
}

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
    release(latest)
}

/// Lê o JSON da lista de releases ([`RELEASES_URL`]) e devolve a de
/// versão mais alta; pré-releases só contam com `prerelease`.
#[must_use]
pub fn parse_releases(json: &str, prerelease: bool) -> Option<Release> {
    let all: Vec<Latest> = serde_json::from_str(json).ok()?;
    all.into_iter()
        .filter(|r| !r.draft && (prerelease || !r.prerelease))
        .filter_map(release)
        .filter_map(|r| Some((Version::parse(&r.version)?, r)))
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, r)| r)
}

/// A versão no formato `X.Y.Z[-pre]`, sem o `v`; `None` se não for.
#[must_use]
pub fn normalize(version: &str) -> Option<String> {
    Version::parse(version).map(|_| version.trim_start_matches('v').to_owned())
}

/// A versão é uma pré-release (`1.0.0-beta.4`)?
#[must_use]
pub fn is_prerelease(version: &str) -> bool {
    Version::parse(version).is_some_and(|v| !v.is_final)
}

fn release(r: Latest) -> Option<Release> {
    if !r.html_url.starts_with("https://") {
        return None;
    }
    let version = r.tag_name.trim_start_matches('v').to_owned();
    Version::parse(&version)?;
    Some(Release {
        version,
        notes_url: r.html_url,
    })
}

/// `candidate` é mais nova que `current`? Como no semver: `1.0.0` >
/// `1.0.0-beta.4` > `1.0.0-beta.1` > `1.0.0-alpha.1`. Versões fora do
/// formato `X.Y.Z[-pre]` nunca são.
#[must_use]
pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (Version::parse(candidate), Version::parse(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

/// Uma versão comparável. A ordem dos campos é a da comparação: o
/// `X.Y.Z`, depois final acima de pré-release, depois os pedaços da
/// pré-release (número abaixo de texto, como no semver).
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Version {
    core: (u64, u64, u64),
    is_final: bool,
    pre: Vec<Ident>,
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Ident {
    Num(u64),
    Text(String),
}

impl Version {
    fn parse(v: &str) -> Option<Self> {
        let v = v.trim_start_matches('v');
        let (core, pre) = match v.split_once('-') {
            Some((c, p)) => (c, Some(p)),
            None => (v, None),
        };
        let mut parts = core.split('.');
        let mut next = || parts.next()?.parse::<u64>().ok();
        let core = (next()?, next()?, next()?);
        if parts.next().is_some() {
            return None;
        }
        let pre = match pre {
            None => Vec::new(),
            Some(p) => p.split('.').map(Ident::parse).collect::<Option<_>>()?,
        };
        Some(Self {
            core,
            is_final: pre.is_empty(),
            pre,
        })
    }
}

impl Ident {
    fn parse(s: &str) -> Option<Self> {
        if s.is_empty() || !s.chars().all(|c| c.is_ascii_alphanumeric()) {
            return None;
        }
        Some(
            s.parse()
                .map_or_else(|_| Self::Text(s.to_owned()), Self::Num),
        )
    }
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
    /// Última versão que abriu (para o "Atualizado" depois de atualizar).
    #[serde(default)]
    pub ran: Option<String>,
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

    /// Marca `current` como a versão que abriu; devolve se ela é nova
    /// (atualizou desde a última vez). Sem registro de versão aberta, conta
    /// como atualizado só quem já tinha sido avisado desta versão (quem
    /// atualizou antes do registro existir); instalação nova não conta.
    pub fn open(&mut self, current: &str) -> bool {
        let updated = match &self.ran {
            Some(ran) => ran != current,
            None => self.notified.as_deref() == Some(current),
        };
        self.ran = Some(current.to_owned());
        updated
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
    fn prereleases_come_before_the_final() {
        assert!(is_newer("1.0.0-beta.4", "1.0.0-beta.1"));
        assert!(is_newer("1.0.0-beta.10", "1.0.0-beta.9"));
        assert!(is_newer("1.0.0-beta.1", "1.0.0-alpha.1"));
        assert!(is_newer("1.0.0", "1.0.0-beta.4"));
        assert!(!is_newer("1.0.0-beta.4", "1.0.0"));
        assert!(!is_newer("1.0.0-", "0.9.0"));
        assert!(is_prerelease("1.0.0-beta.1"));
        assert!(!is_prerelease("1.0.0"));
    }

    #[test]
    fn install_command_pins_the_version() {
        let c = install_command("1.0.0-beta.4");
        assert!(
            c.ends_with("get.sh | EXODUS_VERSION=v1.0.0-beta.4 bash"),
            "{c}"
        );
        assert_eq!(install_command("$(rm -rf ~)"), INSTALL_COMMAND);
    }

    #[test]
    fn picks_the_highest_of_the_list() {
        let item = |tag: &str, pre: bool| {
            JSON.replace("v1.4.0", tag)
                .replace("\"prerelease\":false", &format!("\"prerelease\":{pre}"))
        };
        let list = format!(
            "[{},{},{}]",
            item("v1.0.0-beta.3", true),
            item("v1.0.0-beta.4", true),
            item("v0.9.0", false)
        );
        let version = |pre| parse_releases(&list, pre).map(|r| r.version);
        assert_eq!(version(true).as_deref(), Some("1.0.0-beta.4"));
        assert_eq!(version(false).as_deref(), Some("0.9.0"));
        assert_eq!(parse_releases("{}", true), None);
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
            ran: Some("1.3.0".into()),
        };
        seen.save(&path)?;
        assert_eq!(Seen::load(&path), seen);
        std::fs::write(&path, "{")?;
        assert_eq!(Seen::load(&path), Seen::default());
        Ok(())
    }

    #[test]
    fn open_says_when_the_version_changed() {
        let mut fresh = Seen::default();
        assert!(!fresh.open("1.4.0"), "instalação nova");
        assert!(!fresh.open("1.4.0"), "mesma versão");
        assert!(fresh.open("1.5.0"), "atualizou");
        assert_eq!(fresh.ran.as_deref(), Some("1.5.0"));

        let mut old = Seen {
            notified: Some("1.4.0".into()),
            ..Seen::default()
        };
        assert!(old.open("1.4.0"), "avisado antes do registro e atualizou");
        let mut other = Seen {
            notified: Some("1.5.0".into()),
            ..Seen::default()
        };
        assert!(
            !other.open("1.4.0"),
            "avisado de outra, ainda não atualizou"
        );
    }
}

//! As releases publicadas, para `exodus update`: listar, achar uma versão,
//! saber se os pacotes já subiram e como este binário foi instalado.
//!
//! Sem rede aqui: o app baixa o JSON de [`crate::update::RELEASES_URL`].

use std::cmp::Ordering;
use std::path::Path;

use serde::Deserialize;

use crate::update::is_newer;

/// O instalador de uma linha (o mesmo do README).
pub const GET_SH_URL: &str =
    "https://raw.githubusercontent.com/stanleygomes/exodus/master/bin/get.sh";

/// Onde ficam os pacotes de uma versão.
const DOWNLOAD_BASE: &str = "https://github.com/stanleygomes/exodus/releases/download";

/// Uma release da lista.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    /// Versão sem o `v` (`1.4.1`).
    pub version: String,
    /// Marcada como pré-release.
    pub prerelease: bool,
    /// O `.tar.gz` já está anexado (o workflow anexa depois de criar a
    /// release: alguns minutos sem pacote).
    pub packaged: bool,
    /// Página da release (as novidades).
    pub notes_url: String,
}

#[derive(Deserialize)]
struct Raw {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
}

/// Lê a lista do GitHub: sem rascunhos nem versões fora do formato, da
/// mais nova para a mais velha. JSON ilegível = lista vazia.
#[must_use]
pub fn parse_list(json: &str) -> Vec<Listed> {
    let raw: Vec<Raw> = serde_json::from_str(json).unwrap_or_default();
    let mut out: Vec<Listed> = raw
        .into_iter()
        .filter(|r| !r.draft && r.html_url.starts_with("https://"))
        .filter_map(|r| {
            let version = crate::update::normalize(&r.tag_name)?;
            let tarball = file_name(&version, Package::Tarball);
            Some(Listed {
                packaged: r.assets.iter().any(|a| a.name == tarball),
                prerelease: r.prerelease,
                notes_url: r.html_url,
                version,
            })
        })
        .collect();
    out.sort_by(|a, b| newest_first(&a.version, &b.version));
    out
}

fn newest_first(a: &str, b: &str) -> Ordering {
    if is_newer(a, b) {
        Ordering::Less
    } else if is_newer(b, a) {
        Ordering::Greater
    } else {
        Ordering::Equal
    }
}

/// A mais nova; pré-release só conta com `prerelease` (quem roda uma
/// beta quer a próxima beta).
#[must_use]
pub fn latest(list: &[Listed], prerelease: bool) -> Option<&Listed> {
    list.iter().find(|r| prerelease || !r.prerelease)
}

/// A release de `version` (com ou sem `v`).
#[must_use]
pub fn find<'a>(list: &'a [Listed], version: &str) -> Option<&'a Listed> {
    let v = version.trim_start_matches('v');
    list.iter().find(|r| r.version == v)
}

/// Os pacotes de uma release.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Package {
    /// O `.tar.gz` do instalador de uma linha.
    Tarball,
    /// O `.deb`.
    Deb,
    /// A AppImage.
    AppImage,
}

/// O nome do arquivo de um pacote (como o workflow `release` anexa).
#[must_use]
pub fn file_name(version: &str, package: Package) -> String {
    let v = version.trim_start_matches('v');
    match package {
        Package::Tarball => format!("exodus-v{v}-linux-x86_64.tar.gz"),
        Package::Deb => format!("exodus-v{v}-linux-amd64.deb"),
        Package::AppImage => format!("exodus-v{v}-linux-x86_64.AppImage"),
    }
}

/// O endereço de download de um pacote.
#[must_use]
pub fn download_url(version: &str, package: Package) -> String {
    let v = version.trim_start_matches('v');
    format!("{DOWNLOAD_BASE}/v{v}/{}", file_name(v, package))
}

/// Como este binário foi instalado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Installed {
    /// Pelo instalador de uma linha, com este prefixo (`~/.local`): o
    /// `update` roda o instalador de novo, no mesmo lugar.
    Installer(std::path::PathBuf),
    /// Pelo `.deb` (`/usr/bin`): atualizar pede `sudo apt`.
    Deb,
    /// Rodando como AppImage: baixa-se outra.
    AppImage,
    /// Outro jeito (compilado à mão, `cargo run`).
    Other,
}

/// Pelo caminho do binário e se roda como AppImage.
#[must_use]
pub fn installed(exe: &Path, home: &Path, appimage: bool) -> Installed {
    if appimage {
        return Installed::AppImage;
    }
    if exe.starts_with("/usr/") {
        return Installed::Deb;
    }
    let bin = exe.parent().filter(|b| b.ends_with("bin"));
    match bin.and_then(Path::parent) {
        Some(prefix) if exe.starts_with(home.join(".local")) => {
            Installed::Installer(prefix.to_path_buf())
        }
        _ => Installed::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = r#"[
      {"tag_name":"v1.4.0","html_url":"https://x/v1.4.0","assets":[{"name":"exodus-v1.4.0-linux-x86_64.tar.gz"}]},
      {"tag_name":"v1.4.1","html_url":"https://x/v1.4.1","assets":[]},
      {"tag_name":"v1.5.0-beta.1","html_url":"https://x/b","prerelease":true,"assets":[]},
      {"tag_name":"v9.9.9","html_url":"https://x/d","draft":true},
      {"tag_name":"lixo","html_url":"https://x/l"}
    ]"#;

    #[test]
    fn lista_da_mais_nova_sem_rascunho_nem_lixo() {
        let list = parse_list(LIST);
        let v: Vec<&str> = list.iter().map(|r| r.version.as_str()).collect();
        assert_eq!(v, ["1.5.0-beta.1", "1.4.1", "1.4.0"]);
        assert!(find(&list, "v1.4.0").is_some_and(|r| r.packaged));
        assert!(
            find(&list, "1.4.1").is_some_and(|r| !r.packaged),
            "sem pacote ainda"
        );
        assert!(find(&list, "1.3.0").is_none());
        assert!(parse_list("nada").is_empty());
    }

    #[test]
    fn a_ultima_ignora_pre_release_de_quem_roda_final() {
        let list = parse_list(LIST);
        assert_eq!(
            latest(&list, false).map(|r| r.version.as_str()),
            Some("1.4.1")
        );
        assert_eq!(
            latest(&list, true).map(|r| r.version.as_str()),
            Some("1.5.0-beta.1")
        );
    }

    #[test]
    fn nomes_e_enderecos_dos_pacotes() {
        assert_eq!(
            download_url("v1.4.1", Package::Tarball),
            "https://github.com/stanleygomes/exodus/releases/download/v1.4.1/exodus-v1.4.1-linux-x86_64.tar.gz"
        );
        assert_eq!(
            file_name("1.4.1", Package::Deb),
            "exodus-v1.4.1-linux-amd64.deb"
        );
    }

    #[test]
    fn jeito_de_instalar_pelo_caminho() {
        let home = Path::new("/home/a");
        let local = Path::new("/home/a/.local/bin/exodus");
        assert_eq!(
            installed(local, home, false),
            Installed::Installer("/home/a/.local".into())
        );
        assert_eq!(installed(local, home, true), Installed::AppImage);
        assert_eq!(
            installed(Path::new("/usr/bin/exodus"), home, false),
            Installed::Deb
        );
        let dev = Path::new("/home/a/src/target/debug/exodus");
        assert_eq!(installed(dev, home, false), Installed::Other);
    }
}

//! `exodus version` e `exodus update`: a versão que roda, as releases do
//! GitHub e instalar a última ou uma escolhida (dono, 2026-12-23).
//!
//! Instalado pelo instalador de uma linha, o `update` roda o mesmo
//! `get.sh` (confere sha256 e origem) no mesmo prefixo; pelo `.deb` ou
//! como AppImage, diz como pegar a versão (o `.deb` pede `sudo`).

use std::path::Path;
use std::process::{Command as Process, Stdio};

use exodus_cli::args::UpdateCmd;
use exodus_core::releases::{self, Installed, Listed, Package};
use exodus_core::update;
use serde_json::{Value, json};

use super::run::{Done, Fail, pretty};
use crate::update_check::{CURRENT, URL_ENV, fetch};

/// Troca o instalador (testes: um script local, `file://`).
const GET_ENV: &str = "EXODUS_GET_URL";

/// Roda `version` ou `update`.
pub(super) fn run(cmd: &UpdateCmd, json: bool) -> Done {
    match cmd {
        UpdateCmd::Version => Ok(version(json)),
        UpdateCmd::Check => check(json),
        UpdateCmd::List => list(json),
        UpdateCmd::Install(v) => install(v.as_deref(), json),
    }
}

fn this_install() -> Installed {
    let (Ok(exe), Some(home)) = (std::env::current_exe(), std::env::var_os("HOME")) else {
        return Installed::Other;
    };
    let appimage = std::env::var_os("APPIMAGE").is_some();
    releases::installed(&exe, Path::new(&home), appimage)
}

/// O nome do jeito de instalar no JSON.
fn install_id(i: &Installed) -> &'static str {
    match i {
        Installed::Installer(_) => "installer", // no-i18n: valor do JSON
        Installed::Deb => "deb",                // no-i18n: valor do JSON
        Installed::AppImage => "appimage",      // no-i18n: valor do JSON
        Installed::Other => "other",            // no-i18n: valor do JSON
    }
}

fn version(json: bool) -> String {
    let installed = this_install();
    let exe = std::env::current_exe().unwrap_or_default();
    if json {
        return pretty(&json!({
            "version": CURRENT,
            "install": install_id(&installed),
            "exe": exe.display().to_string(),
        }));
    }
    let how = match &installed {
        Installed::Installer(prefix) => t!("cli.update.how_installer", prefix = prefix.display()),
        Installed::Deb => t!("cli.update.how_deb").to_owned(),
        Installed::AppImage => t!("cli.update.how_appimage").to_owned(),
        Installed::Other => t!("cli.update.how_other", path = exe.display()),
    };
    format!("exodus v{CURRENT}\n{how}") // no-i18n: saída de máquina
}

/// As releases do GitHub, da mais nova para a mais velha.
fn releases_list() -> Result<Vec<Listed>, Fail> {
    let url = std::env::var(URL_ENV).unwrap_or_else(|_| update::RELEASES_URL.to_owned());
    let list = fetch(&url)
        .map(|j| releases::parse_list(&j))
        .unwrap_or_default();
    if list.is_empty() {
        return Err(Fail(1, t!("cli.update.failed").to_owned()));
    }
    Ok(list)
}

fn check(json: bool) -> Done {
    let list = releases_list()?;
    let latest = releases::latest(&list, update::is_prerelease(CURRENT))
        .map_or(CURRENT, |r| r.version.as_str());
    let newer = update::is_newer(latest, CURRENT);
    if json {
        return Ok(pretty(
            &json!({ "current": CURRENT, "latest": latest, "newer": newer }),
        ));
    }
    Ok(if newer {
        t!("cli.update.newer", latest = latest, current = CURRENT)
    } else {
        t!("cli.update.up_to_date", current = CURRENT)
    })
}

fn list(json: bool) -> Done {
    let list = releases_list()?;
    let shown = list.iter().take(10);
    if json {
        let rows: Vec<Value> = shown
            .map(|r| {
                json!({
                    "version": r.version,
                    "prerelease": r.prerelease,
                    "packaged": r.packaged,
                    "installed": r.version == CURRENT,
                })
            })
            .collect();
        return Ok(pretty(&Value::Array(rows)));
    }
    let lines: Vec<String> = shown
        .map(|r| {
            let mut tags = Vec::new();
            if r.version == CURRENT {
                tags.push(t!("cli.update.tag_installed"));
            }
            if r.prerelease {
                tags.push(t!("cli.update.tag_prerelease"));
            }
            if !r.packaged {
                tags.push(t!("cli.update.tag_packaging"));
            }
            match tags.is_empty() {
                true => format!("v{}", r.version),
                false => format!("v{:<14} {}", r.version, tags.join(", ")),
            }
        })
        .collect();
    Ok(lines.join("\n"))
}

/// A release pedida (ou a última), já com os pacotes.
fn target(list: &[Listed], version: Option<&str>) -> Result<Listed, Fail> {
    let found = match version {
        Some(v) => releases::find(list, v),
        None => releases::latest(list, update::is_prerelease(CURRENT)),
    };
    let Some(r) = found else {
        let v = version.unwrap_or_default();
        return Err(Fail(1, t!("cli.update.not_found", version = v)));
    };
    if !r.packaged {
        return Err(Fail(1, t!("cli.update.packaging", version = r.version)));
    }
    Ok(r.clone())
}

fn install(version: Option<&str>, json: bool) -> Done {
    let r = target(&releases_list()?, version)?;
    if version.is_none() && !update::is_newer(&r.version, CURRENT) {
        return Ok(t!("cli.update.up_to_date", current = CURRENT));
    }
    let v = r.version.as_str();
    let manual = |text: String, url: String| -> Done {
        match json {
            true => Ok(pretty(
                &json!({ "version": v, "installed": false, "url": url }),
            )),
            false => Ok(text),
        }
    };
    match this_install() {
        Installed::Installer(prefix) => run_installer(v, &prefix, json),
        Installed::Deb => {
            let url = releases::download_url(v, Package::Deb);
            let file = releases::file_name(v, Package::Deb);
            let cmd = format!("curl -fLO {url} && sudo apt install ./{file}"); // no-i18n: comando
            manual(t!("cli.update.deb", version = v, command = cmd), url)
        }
        Installed::AppImage => {
            let url = releases::download_url(v, Package::AppImage);
            manual(t!("cli.update.appimage", version = v, url = url), url)
        }
        Installed::Other => manual(
            t!("cli.update.other", version = v, url = r.notes_url.as_str()),
            r.notes_url.clone(),
        ),
    }
}

/// O `get.sh` com a versão e o prefixo; a saída dele vai direto ao
/// terminal.
fn run_installer(version: &str, prefix: &Path, json: bool) -> Done {
    let url = std::env::var(GET_ENV).unwrap_or_else(|_| releases::GET_SH_URL.to_owned());
    // no-i18n: script de shell
    let script = r#"set -o pipefail; curl -fsSL --proto '=https,file' "$1" | bash"#;
    let status = Process::new("bash")
        .args(["-c", script, "exodus", &url])
        .env("EXODUS_VERSION", format!("v{version}"))
        .env("EXODUS_PREFIX", prefix)
        .stdin(Stdio::null())
        .stdout(if json {
            Stdio::null()
        } else {
            Stdio::inherit()
        })
        .status()
        .map_err(|e| Fail(1, t!("cli.io", error = e)))?;
    if !status.success() {
        return Err(Fail(1, t!("cli.update.install_failed", version = version)));
    }
    Ok(match json {
        true => pretty(&json!({ "version": version, "installed": true })),
        false => t!("cli.update.installed", version = version),
    })
}

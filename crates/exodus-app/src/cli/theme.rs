//! `exodus theme check|install` (sem janela), a saída legível de `theme
//! list|set` e `exodus skill`.

use std::path::{Path, PathBuf};

use exodus_cli::api::AppCall;
use exodus_cli::args::{SkillCmd, ThemeCmd};
use exodus_cli::client;
use exodus_cli::skill::targets;
use exodus_core::config::Paths;
use serde_json::{Value, json};

use super::run::{Done, Fail, pretty};
use crate::settings::themes::check::{Issue, Report, check};

/// A skill para agentes (`skills/exodus/SKILL.md` do repositório).
pub const SKILL: &str = include_str!("../../../../skills/exodus/SKILL.md");

fn io(e: impl std::fmt::Display) -> Fail {
    Fail(1, t!("cli.io", error = e))
}

/// Roda `theme check|install`.
pub(super) fn run(cmd: &ThemeCmd, json: bool) -> Done {
    match cmd {
        ThemeCmd::Check(file) => {
            let report = read_report(file, None)?;
            finish(&report, json, None)
        }
        ThemeCmd::Install { file, name } => install(file, name.as_deref(), json),
    }
}

fn read_report(file: &Path, name: Option<&str>) -> Result<Report, Fail> {
    let text = std::fs::read_to_string(file).map_err(io)?;
    let name = name
        .map(str::to_owned)
        .or_else(|| file.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_default();
    Ok(check(&name, &text))
}

fn install(file: &Path, name: Option<&str>, json: bool) -> Done {
    let report = read_report(file, name)?;
    if !report.ok() {
        return finish(&report, json, None);
    }
    let dir = Paths::from_env().map_err(io)?.themes_dir();
    let dest = dir.join(&report.name);
    let tmp = dir.join(format!(".{}.tmp", report.name)); // no-i18n: nome de arquivo
    std::fs::create_dir_all(&dir)
        .and_then(|()| std::fs::copy(file, &tmp))
        .and_then(|_| std::fs::rename(&tmp, &dest))
        .map_err(io)?;
    let loaded = wait_loaded(&report.name);
    finish(&report, json, Some((&dest, loaded)))
}

/// Quanto o `install` espera o Exodus aberto reler a pasta.
const LOAD_WITHIN: std::time::Duration = std::time::Duration::from_secs(3);

/// O Exodus aberto já carregou o tema? `None` = fechado. Sem isso, um
/// `theme list` logo depois do `install` ainda não o via (o vigia relê
/// a pasta um instante depois).
fn wait_loaded(name: &str) -> Option<bool> {
    let deadline = std::time::Instant::now() + LOAD_WITHIN;
    loop {
        let v = client::call(&AppCall::Themes.request()).ok()?;
        let has = v["themes"]
            .as_array()
            .is_some_and(|ts| ts.iter().any(|t| t["name"] == name));
        if has || std::time::Instant::now() >= deadline {
            return Some(has);
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// O relatório (e o caminho instalado); erro = código 1.
fn finish(report: &Report, json: bool, installed: Option<(&PathBuf, Option<bool>)>) -> Done {
    let text = if json {
        let mut v = report.to_json();
        if let Some((p, loaded)) = installed {
            v["path"] = json!(p.to_string_lossy());
            v["loaded"] = json!(loaded);
        }
        pretty(&v)
    } else {
        human(report, installed)
    };
    if report.ok() {
        Ok(text)
    } else {
        Err(Fail(1, text))
    }
}

fn human(report: &Report, installed: Option<(&PathBuf, Option<bool>)>) -> String {
    let name = report.name.as_str();
    let mut lines = vec![match (&report.theme, report.ok()) {
        (Some(t), true) => t!("cli.theme.valid", name = name, side = side(t.is_dark())),
        _ => t!("cli.theme.invalid", name = name),
    }];
    for issue in &report.issues {
        let text = issue_text(issue);
        lines.push(if issue.is_error() {
            t!("cli.theme.error", text = text)
        } else {
            t!("cli.theme.warning", text = text)
        });
    }
    if let Some((p, loaded)) = installed {
        lines.push(t!("cli.theme.installed", path = p.display()));
        lines.push(
            match loaded {
                Some(true) => t!("cli.theme.loaded"),
                Some(false) => t!("cli.theme.not_loaded"),
                None => t!("cli.theme.closed"),
            }
            .to_owned(),
        );
    }
    lines.join("\n")
}

fn side(dark: bool) -> &'static str {
    if dark {
        t!("cli.theme.dark")
    } else {
        t!("cli.theme.light")
    }
}

fn issue_text(issue: &Issue) -> String {
    match issue {
        Issue::Missing(key) => t!("cli.theme.missing", key = key),
        Issue::BadValue { line, key } => t!("cli.theme.bad_value", line = line, key = key),
        Issue::BuiltinName => t!("cli.theme.builtin_name").to_owned(),
        Issue::BadName => t!("cli.theme.bad_name").to_owned(),
        Issue::LowContrast { what, ratio, min } => t!(
            "cli.theme.low_contrast",
            what = what,
            ratio = format!("{ratio:.2}"),
            min = min
        ),
        Issue::UnknownKey { line, key } => t!("cli.theme.unknown_key", line = line, key = key),
        Issue::Palette(n) => t!("cli.theme.palette", count = n),
    }
}

/// `theme list` legível: um tema por linha, o em uso marcado.
pub(super) fn list(v: &Value) -> String {
    let in_use = v["in_use"].as_str().unwrap_or_default();
    let mut out: Vec<String> = v["themes"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|t| {
            let name = t["name"].as_str().unwrap_or_default();
            let mark = if name == in_use { "*" } else { " " }; // no-i18n: marca
            let side = side(t["dark"].as_bool().unwrap_or_default());
            format!("{mark} {name} ({side})") // no-i18n: nome (lado)
        })
        .collect();
    if let Some(dir) = v["dir"].as_str() {
        out.push(t!("cli.theme.dir", dir = dir));
    }
    out.join("\n")
}

/// `theme set` legível.
pub(super) fn set(v: &Value) -> String {
    let s = |k: &str| v[k].as_str().unwrap_or_default();
    t!(
        "cli.theme.set",
        name = s("name"),
        side = side(s("side") == "dark"),
        in_use = s("in_use")
    )
}

/// `exodus skill [install]`: grava em cada agente e lista onde.
pub(super) fn skill(cmd: &SkillCmd, json: bool) -> Done {
    let SkillCmd::Install { agents, dir } = cmd else {
        return Ok(SKILL.to_owned());
    };
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|h| h.is_absolute())
        .ok_or_else(|| Fail(1, t!("cli.skill.no_home").to_owned()))?;
    let dir = dir
        .as_deref()
        .map(std::path::absolute)
        .transpose()
        .map_err(io)?;
    let targets = targets(&home, agents, dir.as_deref(), Path::is_dir);
    for (_, path) in &targets {
        path.parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(path, SKILL))
            .map_err(io)?;
    }
    if json {
        let list: Vec<Value> = targets
            .iter()
            .map(|(agent, p)| json!({ "agent": agent, "path": p.to_string_lossy() }))
            .collect();
        return Ok(pretty(&Value::Array(list)));
    }
    Ok(targets
        .iter()
        .map(|(agent, p)| t!("cli.skill.installed", agent = agent, path = p.display()))
        .collect::<Vec<_>>()
        .join("\n"))
}

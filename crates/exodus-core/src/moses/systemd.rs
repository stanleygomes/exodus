//! O disparo das rotinas: um par `exodus-moses-<id>.timer`/`.service` do
//! `systemd --user` por rotina ligada, em `~/.config/systemd/user/`. Roda
//! com o Exodus fechado e depois de reiniciar (`Persistent=true` roda a que
//! passou com o PC desligado). [`sync`] deixa as unidades iguais à pasta.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::MosesError;
use super::routine::Routine;
use crate::config::Paths;

/// O começo do nome das unidades (o resto é o id da rotina).
pub const PREFIX: &str = "exodus-moses-";

/// Quem fala com o `systemctl --user` (troca nos testes).
pub trait Systemctl {
    /// Roda `systemctl --user <args>` e devolve a saída.
    ///
    /// # Errors
    /// Quando não roda ou sai com erro.
    fn run(&self, args: &[&str]) -> Result<String, MosesError>;
}

/// O `systemctl` de verdade.
pub struct UserSystemctl;

impl Systemctl for UserSystemctl {
    fn run(&self, args: &[&str]) -> Result<String, MosesError> {
        let out = Command::new("systemctl")
            .arg("--user")
            .args(args)
            .output()
            .map_err(|_| MosesError::NoSystemd)?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).into_owned())
        } else {
            Err(MosesError::Systemctl(
                String::from_utf8_lossy(&out.stderr).trim().to_owned(),
            ))
        }
    }
}

/// `~/.config/systemd/user`.
#[must_use]
pub fn unit_dir(paths: &Paths) -> PathBuf {
    let config_home = paths.config_dir().parent().unwrap_or(paths.config_dir());
    config_home.join("systemd").join("user")
}

/// O nome do timer de uma rotina.
#[must_use]
pub fn timer_name(id: &str) -> String {
    format!("{PREFIX}{id}.timer")
}

/// Como o timer chama a rotina: o binário e o `PATH` de quem sincronizou
/// (o agente costuma morar em `~/.local/bin`, que o systemd não vê).
#[derive(Debug, Clone)]
pub struct Launcher {
    /// O `exodus`.
    pub exodus: String,
    /// O `PATH`.
    pub path: String,
}

/// Um valor entre aspas para um arquivo de unidade.
fn quoted(text: &str) -> String {
    let inner = text
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('%', "%%");
    format!("\"{inner}\"")
}

/// O `.service`.
#[must_use]
pub fn service_text(routine: &Routine, launcher: &Launcher) -> String {
    format!(
        "[Unit]\nDescription=Exodus Moses: {name}\n\n[Service]\nType=oneshot\n\
         Environment={path}\nExecStart={exe} moses routine run {id} --scheduled\n",
        name = routine.name.replace('%', "%%").replace('\n', " "),
        path = quoted(&format!("PATH={}", launcher.path)),
        exe = quoted(&launcher.exodus),
        id = routine.id,
    )
}

/// O `.timer`.
#[must_use]
pub fn timer_text(routine: &Routine) -> String {
    format!(
        "[Unit]\nDescription=Exodus Moses: {name}\n\n[Timer]\nOnCalendar={when}\n\
         Persistent=true\n\n[Install]\nWantedBy=timers.target\n",
        name = routine.name.replace('%', "%%").replace('\n', " "),
        when = routine.when.on_calendar(),
    )
}

/// Grava se mudou; diz se mudou.
fn put(path: &Path, text: &str) -> Result<bool, MosesError> {
    if std::fs::read_to_string(path).is_ok_and(|t| t == text) {
        return Ok(false);
    }
    std::fs::write(path, text).map_err(|e| MosesError::io(path, e))?;
    Ok(true)
}

/// Os ids que já têm timer na pasta.
fn installed(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            Some(
                name.strip_prefix(PREFIX)?
                    .strip_suffix(".timer")?
                    .to_owned(),
            )
        })
        .collect()
}

/// Deixa as unidades iguais às rotinas: cria, troca e tira.
///
/// # Errors
/// Quando a pasta não grava ou o `systemctl` falha.
pub fn sync(
    dir: &Path,
    routines: &[Routine],
    launcher: &Launcher,
    ctl: &dyn Systemctl,
) -> Result<(), MosesError> {
    std::fs::create_dir_all(dir).map_err(|e| MosesError::io(dir, e))?;
    let on: Vec<&Routine> = routines.iter().filter(|r| r.enabled).collect();
    let mut dirty = false;
    for id in installed(dir) {
        if on.iter().any(|r| r.id == id) {
            continue;
        }
        let _ = ctl.run(&["disable", "--now", &timer_name(&id)]);
        for ext in ["timer", "service"] {
            let _ = std::fs::remove_file(dir.join(format!("{PREFIX}{id}.{ext}")));
        }
        dirty = true;
    }
    let mut changed = Vec::new();
    for r in &on {
        let service = put(
            &dir.join(format!("{PREFIX}{}.service", r.id)),
            &service_text(r, launcher),
        )?;
        let timer = put(&dir.join(timer_name(&r.id)), &timer_text(r))?;
        if service || timer {
            changed.push(timer_name(&r.id));
        }
    }
    if dirty || !changed.is_empty() {
        ctl.run(&["daemon-reload"])?;
    }
    for r in &on {
        let name = timer_name(&r.id);
        ctl.run(&["enable", "--now", &name])?;
        if changed.contains(&name) {
            ctl.run(&["restart", &name])?;
        }
    }
    Ok(())
}

/// A próxima vez de cada rotina com timer, em segundos Unix.
#[must_use]
pub fn next_runs(ctl: &dyn Systemctl) -> HashMap<String, u64> {
    let pattern = format!("{PREFIX}*");
    let Ok(text) = ctl.run(&["list-timers", "--all", "--output=json", &pattern]) else {
        return HashMap::new();
    };
    let Ok(list) = serde_json::from_str::<Vec<serde_json::Value>>(&text) else {
        return HashMap::new();
    };
    list.iter()
        .filter_map(|t| {
            let unit = t.get("unit")?.as_str()?;
            let id = unit.strip_prefix(PREFIX)?.strip_suffix(".timer")?;
            let next = t.get("next")?.as_u64()?;
            Some((id.to_owned(), next / 1_000_000))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::moses::cron::{Cron, When};

    #[derive(Default)]
    struct Fake(RefCell<Vec<String>>);

    impl Systemctl for Fake {
        fn run(&self, args: &[&str]) -> Result<String, MosesError> {
            self.0.borrow_mut().push(args.join(" "));
            Ok(r#"[{"next":1798533095158545,"unit":"exodus-moses-a.timer"}]"#.to_owned())
        }
    }

    fn routine(id: &str, enabled: bool) -> Routine {
        Routine {
            id: id.to_owned(),
            name: format!("Rotina {id} 100%"),
            when: When::Cron(Cron::parse("0 9 * * 1-5").unwrap()),
            prompt: "faz".to_owned(),
            enabled,
        }
    }

    #[test]
    fn sincroniza_cria_troca_e_tira() {
        let tmp = tempfile::tempdir().unwrap();
        let launcher = Launcher {
            exodus: "/opt/ex odus".to_owned(),
            path: "/usr/bin:/home/x/.local/bin".to_owned(),
        };
        let ctl = Fake::default();
        sync(
            tmp.path(),
            &[routine("a", true), routine("b", false)],
            &launcher,
            &ctl,
        )
        .unwrap();
        let service = std::fs::read_to_string(tmp.path().join("exodus-moses-a.service")).unwrap();
        assert!(service.contains("ExecStart=\"/opt/ex odus\" moses routine run a --scheduled"));
        assert!(service.contains("Description=Exodus Moses: Rotina a 100%%"));
        let timer = std::fs::read_to_string(tmp.path().join("exodus-moses-a.timer")).unwrap();
        assert!(timer.contains("OnCalendar=Mon,Tue,Wed,Thu,Fri *-*-* 09:00:00"));
        assert!(!tmp.path().join("exodus-moses-b.timer").exists());
        assert_eq!(
            ctl.0.take(),
            [
                "daemon-reload",
                "enable --now exodus-moses-a.timer",
                "restart exodus-moses-a.timer"
            ]
        );
        // Nada mudou: só garante ligado.
        sync(tmp.path(), &[routine("a", true)], &launcher, &ctl).unwrap();
        assert_eq!(ctl.0.take(), ["enable --now exodus-moses-a.timer"]);
        // Desligou: tira.
        sync(tmp.path(), &[routine("a", false)], &launcher, &ctl).unwrap();
        assert!(!tmp.path().join("exodus-moses-a.timer").exists());
        assert_eq!(
            ctl.0.take(),
            ["disable --now exodus-moses-a.timer", "daemon-reload"]
        );
        assert_eq!(next_runs(&ctl).get("a"), Some(&1_798_533_095));
    }
}

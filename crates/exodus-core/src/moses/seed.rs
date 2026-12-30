//! O que o Exodus grava na pasta do agente, como uma lista: o mesmo
//! conteúdo vai para o disco local ([`Home::prepare`]) ou num tar para um
//! host remoto ([`super::bundle`]).
//!
//! `SOUL.md` e `MEMORY.md` são do agente: só nascem. O resto (as regras,
//! os ponteiros e o `agent.toml`) é reescrito a cada abertura.

use std::path::Path;

use super::{Home, MosesError};
use crate::config::Moses;

const AGENTS: &str = include_str!("agents.md");
const SOUL: &str = include_str!("soul.md");
const MEMORY: &str = include_str!("memory.md");
/// Os arquivos que só apontam para o `AGENTS.md` (cada agente lê o seu).
const POINTERS: [&str; 2] = ["CLAUDE.md", "GEMINI.md"];
/// O trecho das regras que só vale com a CLI do Exodus no host.
const ROUTINES: (&str, &str) = ("<!-- routines -->\n", "<!-- /routines -->\n");
/// No lugar das rotinas, num host sem a CLI do Exodus.
const NO_ROUTINES: &str = "## Routines\n\n\
Routines need Exodus installed on this machine, and it is not. If your \
owner asks for something on a schedule, say so: installing Exodus here \
turns routines on. Never use cron, at or systemd instead.\n\n";
/// As pastas que a pasta do agente sempre tem.
pub const DIRS: [&str; 2] = ["routines", "runs"];
/// O `[moses]` gravado na pasta, para a CLI de um host que não tem o
/// config de quem abriu (as rotinas de um host remoto).
pub const AGENT_FILE: &str = "agent.toml";

/// Com o que montar a pasta.
#[derive(Debug, Clone, Copy)]
pub struct Setup<'a> {
    /// Como o agente chama a CLI do Exodus no host; `None` = não tem
    /// (as regras dizem que não há rotinas).
    pub exodus: Option<&'a str>,
    /// O `[moses]` de quem abre (nome, comando, permissões).
    pub agent: &'a Moses,
}

/// Um arquivo da pasta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seed {
    /// O nome, relativo à pasta.
    pub name: &'static str,
    /// O conteúdo.
    pub text: String,
    /// Só grava se não existe (é do agente).
    pub keep: bool,
}

/// Os arquivos, em ordem.
#[must_use]
pub fn seeds(setup: &Setup<'_>) -> Vec<Seed> {
    let name = setup.agent.name();
    let mut out = vec![
        Seed {
            name: "SOUL.md",
            text: SOUL.replace("{name}", name),
            keep: true,
        },
        Seed {
            name: "MEMORY.md",
            text: MEMORY.to_owned(),
            keep: true,
        },
        Seed {
            name: "AGENTS.md",
            text: rules(setup.exodus, name),
            keep: false,
        },
    ];
    out.extend(POINTERS.map(|p| Seed {
        name: p,
        text: "@AGENTS.md\n".to_owned(),
        keep: false,
    }));
    out.push(Seed {
        name: AGENT_FILE,
        text: agent_file(setup.agent),
        keep: false,
    });
    out
}

/// O `AGENTS.md`, com a CLI e o nome no lugar.
fn rules(exodus: Option<&str>, name: &str) -> String {
    let text = match exodus {
        Some(path) => {
            let exodus = super::command::shell_line(&[path.to_owned()]);
            AGENTS.replace("{exodus}", &exodus)
        }
        None => without_routines(AGENTS),
    };
    text.replace(ROUTINES.0, "")
        .replace(ROUTINES.1, "")
        .replace("{name}", name)
}

fn without_routines(text: &str) -> String {
    match (text.find(ROUTINES.0), text.find(ROUTINES.1)) {
        (Some(a), Some(b)) if a < b => {
            format!(
                "{}{NO_ROUTINES}{}",
                &text[..a],
                &text[b + ROUTINES.1.len()..]
            )
        }
        _ => text.to_owned(),
    }
}

/// O `agent.toml`: o que a CLI de um host sem config precisa.
fn agent_file(agent: &Moses) -> String {
    let mut doc = toml_edit::DocumentMut::new();
    doc["name"] = toml_edit::value(agent.name());
    doc["command"] = toml_edit::value(agent.command.trim());
    doc["skip_permissions"] = toml_edit::value(agent.skip_permissions);
    format!("# Exodus writes this file every time the agent opens.\n{doc}")
}

/// Lê o `agent.toml` de volta (campos que faltam ficam no padrão).
fn read_agent_file(text: &str) -> Option<Moses> {
    let doc: toml_edit::DocumentMut = text.parse().ok()?;
    let string = |k: &str| doc.get(k).and_then(|v| v.as_str()).unwrap_or("").to_owned();
    Some(Moses {
        name: string("name"),
        command: string("command"),
        skip_permissions: doc
            .get("skip_permissions")
            .and_then(toml_edit::Item::as_bool)
            .unwrap_or(false),
        ..Moses::default()
    })
}

impl Home {
    /// Cria o que falta e reescreve as regras.
    ///
    /// # Errors
    /// Quando a pasta ou um arquivo não grava.
    pub fn prepare(&self, setup: &Setup<'_>) -> Result<(), MosesError> {
        std::fs::create_dir_all(self.dir()).map_err(|e| MosesError::io(self.dir(), e))?;
        for dir in DIRS.map(|d| self.dir().join(d)) {
            std::fs::create_dir_all(&dir).map_err(|e| MosesError::io(&dir, e))?;
        }
        for seed in seeds(setup) {
            let path = self.dir().join(seed.name);
            if !(seed.keep && path.exists()) {
                write(&path, &seed.text)?;
            }
        }
        Ok(())
    }

    /// O `[moses]` que a pasta guardou na última abertura, se há.
    #[must_use]
    pub fn read_agent(&self) -> Option<Moses> {
        let text = std::fs::read_to_string(self.dir().join(AGENT_FILE)).ok()?;
        read_agent_file(&text)
    }
}

/// Grava só se mudou (o vigia da pasta não acorda à toa).
fn write(path: &Path, text: &str) -> Result<(), MosesError> {
    if std::fs::read_to_string(path).is_ok_and(|now| now == text) {
        return Ok(());
    }
    crate::config::write_atomic(path, text)
        .map_err(|e| MosesError::io(path, std::io::Error::other(e)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(name: &str) -> Moses {
        Moses {
            name: name.into(),
            command: "claude --model opus".into(),
            skip_permissions: true,
            ..Moses::default()
        }
    }

    #[test]
    fn prepara_sem_apagar_o_que_e_dele() {
        let tmp = tempfile::tempdir().unwrap();
        let home = Home::at(tmp.path().join("moses"));
        let a = agent("");
        let setup = Setup {
            exodus: Some("/opt/exodus bin/exodus"),
            agent: &a,
        };
        home.prepare(&setup).unwrap();
        let agents = std::fs::read_to_string(home.dir().join("AGENTS.md")).unwrap();
        assert!(agents.contains("'/opt/exodus bin/exodus' moses routine add"));
        assert!(!agents.contains("<!--"));
        assert_eq!(
            std::fs::read_to_string(home.dir().join("CLAUDE.md")).unwrap(),
            "@AGENTS.md\n"
        );
        assert!(home.routines_dir().is_dir() && home.runs_dir().is_dir());
        std::fs::write(home.soul(), "eu").unwrap();
        home.prepare(&Setup {
            exodus: Some("exodus"),
            agent: &a,
        })
        .unwrap();
        assert_eq!(std::fs::read_to_string(home.soul()).unwrap(), "eu");
        let agents = std::fs::read_to_string(home.dir().join("AGENTS.md")).unwrap();
        assert!(agents.contains("    exodus moses routine list"));
    }

    #[test]
    fn o_nome_escolhido_vai_nas_regras_e_na_alma_nova() {
        let a = agent("Aarão");
        let all = seeds(&Setup {
            exodus: Some("exodus"),
            agent: &a,
        });
        let text = |n: &str| all.iter().find(|s| s.name == n).unwrap().text.clone();
        assert!(text("AGENTS.md").starts_with("# Aarão\n\nYou are Aarão,"));
        assert!(text("SOUL.md").contains("I am Aarão,") && !text("SOUL.md").contains("{name}"));
    }

    #[test]
    fn sem_a_cli_as_regras_dizem_que_nao_ha_rotinas() {
        let a = agent("");
        let all = seeds(&Setup {
            exodus: None,
            agent: &a,
        });
        let rules = &all.iter().find(|s| s.name == "AGENTS.md").unwrap().text;
        assert!(rules.contains("Routines need Exodus installed"));
        assert!(!rules.contains("{exodus}") && !rules.contains("routine add"));
        assert!(rules.contains("## Follow-ups") && rules.contains("When you open"));
    }

    #[test]
    fn o_agent_toml_volta_igual() {
        let tmp = tempfile::tempdir().unwrap();
        let home = Home::at(tmp.path().join("moses"));
        let a = agent("Aarão");
        home.prepare(&Setup {
            exodus: None,
            agent: &a,
        })
        .unwrap();
        let back = home.read_agent().unwrap();
        assert_eq!(back.name(), "Aarão");
        assert_eq!(back.command, "claude --model opus");
        assert!(back.skip_permissions);
    }
}

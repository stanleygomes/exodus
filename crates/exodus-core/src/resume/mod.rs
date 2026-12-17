//! Retomar os agentes depois de reiniciar o PC (dono, 2026-12-17).
//!
//! O Rex devolve as sessões e os blocos com o mesmo id e o shell na mesma
//! pasta, mas não o programa que rodava. Enquanto um agente roda num
//! bloco, o app anota aqui o comando que retoma a conversa dele; depois de
//! reiniciar, digita esse comando no shell do mesmo bloco.
//!
//! Sem instalar nada nos agentes: o id da conversa sai dos arquivos que o
//! próprio agente mantém, só lendo (só no host local).
//!
//! - Claude Code: `~/.claude/sessions/<pid>.json` tem o `sessionId`.
//! - Antigravity (`agy`): o processo mantém aberto
//!   `presence/<conversa>.lock` ([`crate::agent_title`]).
//! - Codex: a conversa roda num serviço à parte, sem rastro no processo do
//!   painel; retoma a mais recente da pasta (`codex resume --last`).
//!
//! Se um formato mudar, o agente só deixa de ser retomado.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::detect::{ForegroundProcess, agent_icon};

/// Como achar a conversa de um agente e o comando que a retoma.
struct Recipe {
    /// Ícone do agente em [`crate::detect`] (quem ele é).
    icon: &'static str,
    /// O comando, como se digita.
    program: &'static str,
    /// Flags que escolhem a conversa: saem (a retomada põe a dela).
    drop: &'static [&'static str],
    /// Das que saem, as que levam um valor depois.
    drop_value: &'static [&'static str],
    /// Flags que levam um valor depois (o valor fica junto).
    value: &'static [&'static str],
    /// Onde está a conversa.
    find: Find,
}

/// Onde o id da conversa está.
#[derive(Clone, Copy)]
enum Find {
    /// `~/.claude/sessions/<pid>.json`, campo `sessionId`.
    ClaudePidFile,
    /// Arquivo de presença que o processo mantém aberto.
    AgyPresence,
    /// Sem id: a mais recente da pasta.
    Last,
}

const RECIPES: &[Recipe] = &[
    Recipe {
        icon: "agent.claude",
        program: "claude",
        drop: &[
            "--resume",
            "-r",
            "--continue",
            "-c",
            "--session-id",
            "--fork-session",
            "--from-pr",
        ],
        drop_value: &["--resume", "-r", "--session-id", "--from-pr"],
        value: &[
            "--model",
            "--permission-mode",
            "--effort",
            "--add-dir",
            "--settings",
            "--agent",
            "--agents",
            "--mcp-config",
            "--append-system-prompt",
            "--system-prompt",
            "--allowedTools",
            "--allowed-tools",
            "--disallowedTools",
            "--disallowed-tools",
            "--fallback-model",
        ],
        find: Find::ClaudePidFile,
    },
    Recipe {
        icon: "agent.antigravity",
        program: "agy",
        drop: &[
            "--conversation",
            "-r",
            "--resume",
            "--continue",
            "-c",
            "--prompt-interactive",
            "-i",
            "--new-project",
        ],
        drop_value: &[
            "--conversation",
            "-r",
            "--resume",
            "--prompt-interactive",
            "-i",
        ],
        value: &[
            "--add-dir",
            "--agent",
            "--effort",
            "--mode",
            "--model",
            "--project",
            "--settings",
            "--log-file",
        ],
        find: Find::AgyPresence,
    },
    Recipe {
        icon: "agent.codex",
        program: "codex",
        drop: &["--last", "--all"],
        drop_value: &[],
        value: &[
            "-c",
            "--config",
            "-m",
            "--model",
            "-p",
            "--profile",
            "-s",
            "--sandbox",
            "-a",
            "--ask-for-approval",
            "--enable",
            "--disable",
            "-C",
            "--cd",
            "--add-dir",
            "--local-provider",
        ],
        find: Find::Last,
    },
];

/// O comando que retoma a conversa do agente `p` (só host local; `home`
/// = pasta do usuário). `None` = não é agente retomável, ou a conversa
/// ainda não existe (agente aberto sem mensagem).
#[must_use]
pub fn command_for(home: &Path, p: &ForegroundProcess) -> Option<Vec<String>> {
    let icon = agent_icon(p)?;
    let recipe = RECIPES.iter().find(|r| r.icon == icon)?;
    let mut argv = vec![recipe.program.to_owned()];
    let tail = match recipe.find {
        Find::ClaudePidFile => vec!["--resume".to_owned(), claude_session(home, p.pid?)?],
        Find::AgyPresence => {
            let id = crate::agent_title::conversation_of_pid(p.pid?)?;
            vec!["--conversation".to_owned(), id]
        }
        Find::Last => {
            argv.push("resume".to_owned());
            vec!["--last".to_owned()]
        }
    };
    // O Rex manda só o nome no `argv`; a linha inteira está no /proc
    // (host local).
    let full = p.pid.and_then(cmdline).unwrap_or_else(|| p.argv.clone());
    argv.extend(kept_flags(args_of(&full, p.script.as_deref()), recipe));
    argv.extend(tail);
    Some(argv)
}

/// A linha de comando do processo `pid` (`/proc/<pid>/cmdline`).
fn cmdline(pid: u32) -> Option<Vec<String>> {
    let raw = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let args: Vec<String> = raw
        .split(|b| *b == 0)
        .filter(|a| !a.is_empty())
        .map(|a| String::from_utf8_lossy(a).into_owned())
        .collect();
    (!args.is_empty()).then_some(args)
}

/// Os argumentos depois do programa (ou do script, se roda por node/python).
fn args_of<'a>(argv: &'a [String], script: Option<&str>) -> &'a [String] {
    let skip = script
        .and_then(|s| argv.iter().position(|a| a == s))
        .map_or(1, |i| i + 1);
    argv.get(skip..).unwrap_or(&[])
}

/// As flags com que o agente foi aberto, menos as que escolhem a conversa
/// e menos o texto solto (prompt, subcomando): só voltam as escolhas de
/// modo, modelo, permissão.
fn kept_flags(args: &[String], r: &Recipe) -> Vec<String> {
    let mut out = Vec::new();
    let mut it = args.iter().peekable();
    while let Some(tok) = it.next() {
        if tok == "--" {
            break;
        }
        if !tok.starts_with('-') {
            continue;
        }
        let (name, inline) = tok
            .split_once('=')
            .map_or((tok.as_str(), false), |(n, _)| (n, true));
        let has_value = !inline && it.peek().is_some_and(|n| !n.starts_with('-'));
        if r.drop.contains(&name) {
            if has_value && r.drop_value.contains(&name) {
                it.next();
            }
            continue;
        }
        out.push(tok.clone());
        if has_value && r.value.contains(&name) {
            out.extend(it.next().cloned());
        }
    }
    out
}

/// O `sessionId` do Claude Code de pid `pid`.
fn claude_session(home: &Path, pid: u32) -> Option<String> {
    let path = home
        .join(".claude")
        .join("sessions")
        .join(format!("{pid}.json"));
    let text = std::fs::read_to_string(path).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    let found = value.get("pid")?.as_u64()? == u64::from(pid);
    let id = value.get("sessionId")?.as_str()?;
    (found && !id.is_empty()).then(|| id.to_owned())
}

/// A linha a digitar no shell (com `\n`). Cada argumento entre aspas
/// simples quando precisa; `None` se algum tiver `'`, `\` ou caractere de
/// controle (não dá para citar igual em bash, zsh, fish e nushell).
#[must_use]
pub fn shell_line(argv: &[String]) -> Option<String> {
    let plain = |c: char| c.is_ascii_alphanumeric() || "_-./=:@%+,".contains(c);
    let mut words = Vec::with_capacity(argv.len());
    for a in argv {
        if a.chars().any(|c| c == '\'' || c == '\\' || c.is_control()) {
            return None;
        }
        if !a.is_empty() && a.chars().all(plain) {
            words.push(a.clone());
        } else {
            words.push(format!("'{a}'"));
        }
    }
    Some(format!("{}\n", words.join(" ")))
}

/// O id desta ligada da máquina (muda a cada boot).
#[must_use]
pub fn boot_id() -> Option<String> {
    let id = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").ok()?;
    Some(id.trim().to_owned()).filter(|s| !s.is_empty())
}

/// Um agente anotado num bloco.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// O comando que retoma a conversa.
    pub argv: Vec<String>,
    /// [`boot_id`] de quando foi anotado: só retoma depois de reiniciar.
    pub boot: String,
}

/// As anotações do host local, por id de bloco (`resume.json`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResumeStore {
    /// Bloco → agente.
    pub blocks: BTreeMap<String, Entry>,
}

/// Máximo de anotações guardadas (blocos que sumiram não acumulam sem fim).
const MAX_ENTRIES: usize = 200;

impl ResumeStore {
    /// O arquivo, em `state_dir`.
    #[must_use]
    pub fn path(state_dir: &Path) -> PathBuf {
        state_dir.join("resume.json")
    }

    /// Lê; ausente ou estragado = vazio.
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
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(path, text)
    }

    /// Anota o agente do bloco. `true` = mudou (gravar).
    pub fn set(&mut self, block: &str, entry: Entry) -> bool {
        if self.blocks.get(block) == Some(&entry) {
            return false;
        }
        if !self.blocks.contains_key(block) && self.blocks.len() >= MAX_ENTRIES {
            let first = self.blocks.keys().next().cloned();
            first.map(|k| self.blocks.remove(&k));
        }
        self.blocks.insert(block.to_owned(), entry);
        true
    }

    /// Esquece o bloco (o agente saiu, o painel fechou). `true` = mudou.
    pub fn remove(&mut self, block: &str) -> bool {
        self.blocks.remove(block).is_some()
    }

    /// O comando a retomar no bloco, se o agente dele ficou de antes de
    /// reiniciar (`boot` = o boot de agora).
    #[must_use]
    pub fn pending(&self, block: &str, boot: &str) -> Option<&[String]> {
        let e = self.blocks.get(block)?;
        (e.boot != boot).then_some(e.argv.as_slice())
    }
}

#[cfg(test)]
mod tests;

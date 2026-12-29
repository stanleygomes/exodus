//! A árvore de pids do host local (`/proc`), para achar o agente
//! atrás de um wrapper (dono, 2026-12-28: o Claude rodava por um wrapper,
//! como `op run -- claude …`, e não voltava depois de reiniciar).
//!
//! O processo em primeiro plano pode ser o wrapper (o agente é filho
//! dele) ou o próprio agente (o wrapper é o pai). Nos dois casos a
//! retomada precisa do agente (o pid dá a conversa) e do wrapper (o
//! comando a digitar passa por ele, com o ambiente do wrapper).

use crate::detect::ForegroundProcess;

/// Quantos níveis descer procurando o agente.
const DEPTH: usize = 3;
/// Quantos níveis subir procurando o wrapper (um wrapper em node pode
/// passar por `npx`, `sh -c` e o próprio node antes do agente).
const UP: usize = 8;

/// O processo `pid` como o detector lê: nome (`comm`) e argumentos.
#[must_use]
pub fn read(pid: u32) -> Option<ForegroundProcess> {
    let name = std::fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
    let argv = cmdline(pid)?;
    Some(ForegroundProcess {
        name: name.trim().to_owned(),
        argv0: argv.first().cloned(),
        argv,
        pid: Some(pid),
        ..ForegroundProcess::default()
    })
}

/// A linha de comando do processo `pid` (`/proc/<pid>/cmdline`).
#[must_use]
pub fn cmdline(pid: u32) -> Option<Vec<String>> {
    let raw = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let args: Vec<String> = raw
        .split(|b| *b == 0)
        .filter(|a| !a.is_empty())
        .map(|a| String::from_utf8_lossy(a).into_owned())
        .collect();
    (!args.is_empty()).then_some(args)
}

/// O pai de `pid` (campo 4 de `/proc/<pid>/stat`, depois do `comm`
/// entre parênteses, que pode ter espaço).
#[must_use]
pub fn parent(pid: u32) -> Option<u32> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let rest = &stat[stat.rfind(')')? + 1..];
    rest.split_whitespace().nth(1)?.parse().ok()
}

/// Os filhos de `pid` (varre `/proc`: não depende do
/// `CONFIG_PROC_CHILDREN`).
#[must_use]
pub fn children(pid: u32) -> Vec<u32> {
    let Ok(dir) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    dir.filter_map(Result::ok)
        .filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok())
        .filter(|&c| parent(c) == Some(pid))
        .collect()
}

/// Uma variável do ambiente de `pid` (o mesmo usuário lê).
#[must_use]
pub fn env_var(pid: u32, key: &str) -> Option<String> {
    let raw = std::fs::read(format!("/proc/{pid}/environ")).ok()?;
    raw.split(|b| *b == 0).find_map(|kv| {
        let kv = String::from_utf8_lossy(kv);
        let (k, v) = kv.split_once('=')?;
        (k == key && !v.is_empty()).then(|| v.to_owned())
    })
}

/// O primeiro descendente de `pid` (até [`DEPTH`] níveis, em largura)
/// que `is_agent` aceita.
#[must_use]
pub fn agent_below(
    pid: u32,
    is_agent: &dyn Fn(&ForegroundProcess) -> bool,
) -> Option<ForegroundProcess> {
    let mut level = vec![pid];
    for _ in 0..DEPTH {
        let next: Vec<u32> = level.iter().flat_map(|&p| children(p)).collect();
        if let Some(found) = next.iter().filter_map(|&c| read(c)).find(|p| is_agent(p)) {
            return Some(found);
        }
        if next.is_empty() {
            return None;
        }
        level = next;
    }
    None
}

/// O shell foi aberto para rodar um comando (`sh -c`, `bash -lc`), e não
/// para alguém digitar nele.
fn runs_command(p: &ForegroundProcess) -> bool {
    p.argv
        .iter()
        .skip(1)
        .take_while(|a| a.starts_with('-'))
        .any(|a| !a.starts_with("--") && a.contains('c'))
}

/// Os ancestrais de `pid` até o shell (fora ele), do mais perto ao mais
/// longe, até [`UP`] níveis.
#[must_use]
pub fn ancestors(
    pid: u32,
    is_shell: &dyn Fn(&ForegroundProcess) -> bool,
) -> Vec<ForegroundProcess> {
    let mut out = Vec::new();
    let mut at = pid;
    for _ in 0..UP {
        let Some(up) = parent(at).filter(|&p| p > 1) else {
            break;
        };
        let Some(p) = read(up) else { break };
        // Um shell que roda um comando (`sh -c …`) é do wrapper, não o
        // shell do painel: sobe por cima dele.
        if is_shell(&p) && !runs_command(&p) {
            break;
        }
        out.push(p);
        at = up;
    }
    out
}

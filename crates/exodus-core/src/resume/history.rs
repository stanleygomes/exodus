//! O wrapper que fez `exec` no agente (dono, 2026-12-29: `pstree` mostrou
//! o Claude filho direto do zsh). Depois do `exec` não sobra processo do
//! wrapper, mas sobra a variável `_`: o shell (zsh, bash) põe nela o
//! caminho do programa que roda, e o `exec` mantém o ambiente. Ela diz
//! quem foi; o que foi digitado (os argumentos dele) sai do histórico do
//! shell: a linha mais recente que começa por esse programa e tem o agente.
//!
//! Sem nada de um wrapper em particular: qualquer um que faça `exec`.

use std::path::{Path, PathBuf};

use super::launcher::{base, split};
use super::procs;

/// Programas que aparecem em `_` sem serem um wrapper (o shell roda o
/// agente por eles, ou é o próprio agente).
const NOT_WRAPPERS: &[&str] = &[
    "env", "sh", "bash", "zsh", "dash", "fish", "nu", "node", "nodejs", "bun", "deno", "python",
    "python3", "npx", "exec", "nohup",
];

/// Os históricos que o shell grava, do mais comum ao menos.
const FILES: &[&str] = &[
    ".zsh_history",
    ".histfile",
    ".bash_history",
    ".local/share/fish/fish_history",
];

/// O começo do comando digitado (até o agente) e as flags dele, quando o
/// agente `pid` foi aberto por um wrapper que fez `exec`. `None` = não
/// houve wrapper, ou o histórico não tem a linha.
#[must_use]
pub fn exec_wrapper(
    home: &Path,
    pid: u32,
    is_agent: &dyn Fn(&str) -> bool,
) -> Option<(Vec<String>, Vec<String>)> {
    let ran = procs::env_var(pid, "_")?;
    let name = base(&ran);
    if is_agent(&name) || NOT_WRAPPERS.contains(&name.as_str()) {
        return None;
    }
    let files: Vec<PathBuf> = FILES.iter().map(|f| home.join(f)).collect();
    files
        .iter()
        .filter_map(|f| std::fs::read(f).ok())
        .find_map(|raw| typed_line(&String::from_utf8_lossy(&raw), &name, is_agent))
}

/// Da última linha para trás: a primeira que começa por `wrapper` e tem o
/// agente depois, já cortada em começo e flags.
fn typed_line(
    text: &str,
    wrapper: &str,
    is_agent: &dyn Fn(&str) -> bool,
) -> Option<(Vec<String>, Vec<String>)> {
    text.lines().rev().map(command_of).find_map(|line| {
        // O zsh grava as palavras com aspas (`'--model' 'opus'`).
        let words = crate::moses::command::words(line).ok()?;
        let first = words.first()?;
        (base(first) == wrapper).then(|| split(&words, is_agent))?
    })
}

/// O comando de uma linha do histórico: o zsh com horário
/// (`: 1700000000:0;cmd`) e o fish (`- cmd: cmd`) guardam mais que ele.
fn command_of(line: &str) -> &str {
    if let Some(rest) = line.strip_prefix(": ")
        && let Some((_, cmd)) = rest.split_once(';')
    {
        return cmd.trim();
    }
    line.strip_prefix("- cmd: ").unwrap_or(line).trim()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &[&str]) -> Vec<String> {
        s.iter().map(|a| (*a).to_owned()).collect()
    }

    #[test]
    fn acha_a_ultima_linha_do_wrapper_com_o_agente() {
        let is = |n: &str| n == "claude";
        let zsh = ": 1700000000:0;wrap launch claude --model sonnet\n\
                   : 1700000100:0;ls\n\
                   : 1700000200:0;wrap launch claude --model opus\n\
                   : 1700000300:0;wrap status\n";
        let (head, flags) = typed_line(zsh, "wrap", &is).unwrap();
        assert_eq!(head, v(&["wrap", "launch", "claude"]));
        assert_eq!(flags, v(&["--model", "opus"]));
        let fish = "- cmd: wrap claude\n  when: 1700000000\n";
        assert_eq!(
            typed_line(fish, "wrap", &is).unwrap().0,
            v(&["wrap", "claude"])
        );
        let bash = "/opt/bin/wrap run -- claude -c\n";
        let (head, flags) = typed_line(bash, "wrap", &is).unwrap();
        assert_eq!(head, v(&["/opt/bin/wrap", "run", "--", "claude"]));
        assert_eq!(flags, v(&["-c"]));
        assert!(typed_line("wrap status\nclaude\n", "wrap", &is).is_none());
        let quoted = ": 1700000000:0;wrap launch claude '--model' 'opus-1.1'\n";
        let (head, flags) = typed_line(quoted, "wrap", &is).unwrap();
        assert_eq!(head, v(&["wrap", "launch", "claude"]));
        assert_eq!(flags, v(&["--model", "opus-1.1"]));
    }
}

//! O wrapper que abriu o agente (`op run -- claude --model opus`): o
//! comando da retomada repete o começo dele até o nome do agente e põe as
//! flags e a conversa depois.

use std::path::Path;

/// Interpretadores que rodam o script do wrapper (`/bin/sh /usr/bin/op`).
const RUNNERS: &[&str] = &[
    "sh", "bash", "zsh", "dash", "node", "nodejs", "bun", "deno", "python", "python3", "env",
];

/// O começo do comando até o nome do agente (mais um `--` logo depois, se
/// tiver) e o que vem depois. `None` = nenhum argumento depois do
/// primeiro é o agente (`is_agent` vê o nome).
#[must_use]
pub fn split(
    argv: &[String],
    is_agent: &dyn Fn(&str) -> bool,
) -> Option<(Vec<String>, Vec<String>)> {
    let at = argv
        .iter()
        .enumerate()
        .skip(1)
        .find(|(_, a)| !a.starts_with('-') && is_agent(&base(a)))
        .map(|(i, _)| i)?;
    let mut end = at + 1;
    if argv.get(end).is_some_and(|a| a == "--") {
        end += 1;
    }
    Some((argv[..end].to_vec(), argv[end..].to_vec()))
}

/// O comando como se digita: `/bin/sh /usr/local/bin/op …` vira
/// `op …` (ou o caminho, se o nome sozinho não achar o mesmo arquivo no
/// `PATH`).
#[must_use]
pub fn typed(argv: &[String], path_var: Option<&str>) -> Vec<String> {
    let script = argv.get(1).filter(|s| s.starts_with('/')).filter(|_| {
        argv.first()
            .is_some_and(|a| RUNNERS.contains(&base(a).as_str()))
    });
    let Some(script) = script else {
        return argv.to_vec();
    };
    let name = base(script);
    let same = path_var.is_some_and(|p| on_path(&name, p).is_some_and(|f| same_file(&f, script)));
    let head = if same { name } else { script.clone() };
    std::iter::once(head)
        .chain(argv[2..].iter().cloned())
        .collect()
}

/// O último pedaço do caminho, minúsculo.
pub(super) fn base(arg: &str) -> String {
    arg.rsplit('/').next().unwrap_or(arg).to_lowercase()
}

fn on_path(name: &str, path_var: &str) -> Option<std::path::PathBuf> {
    std::env::split_paths(path_var)
        .map(|d| d.join(name))
        .find(|f| f.is_file())
}

fn same_file(a: &Path, b: &str) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &[&str]) -> Vec<String> {
        s.iter().map(|a| (*a).to_owned()).collect()
    }

    #[test]
    fn corta_no_agente() {
        let is = |n: &str| n == "claude";
        let (head, tail) =
            split(&v(&["op", "run", "--", "claude", "--model", "opus"]), &is).unwrap();
        assert_eq!(head, v(&["op", "run", "--", "claude"]));
        assert_eq!(tail, v(&["--model", "opus"]));
        let (head, tail) = split(&v(&["op", "claude", "--", "-c"]), &is).unwrap();
        assert_eq!((head, tail), (v(&["op", "claude", "--"]), v(&["-c"])));
        assert!(
            split(&v(&["claude", "--model", "x"]), &is).is_none(),
            "o agente não é wrapper"
        );
        assert!(split(&v(&["op", "code"]), &is).is_none());
    }

    #[test]
    fn script_vira_o_nome_digitado() {
        let dir = tempfile::tempdir().unwrap();
        let op = dir.path().join("op");
        std::fs::write(&op, "#!/bin/sh\n").unwrap();
        let script = op.to_string_lossy().into_owned();
        let argv = v(&["/bin/sh", &script, "run", "--", "claude"]);
        let path = dir.path().to_string_lossy().into_owned();
        assert_eq!(typed(&argv, Some(&path)), v(&["op", "run", "--", "claude"]));
        assert_eq!(
            typed(&argv, Some("/nada")),
            v(&[&script, "run", "--", "claude"])
        );
        assert_eq!(
            typed(&v(&["op", "run", "--"]), None),
            v(&["op", "run", "--"])
        );
    }
}

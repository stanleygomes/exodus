//! Os argumentos dos comandos que falam com o Exodus aberto.

use std::path::Path;

use super::{ArgsError, Command, Input, file_arg, text_input, usage};
use crate::api::AppCall;

/// `open arquivo[:linha[:coluna]]`. Um arquivo que existe com `:` no nome
/// vale inteiro.
pub(super) fn open(arg: &str) -> Result<Command, ArgsError> {
    let (file, line, col) = location(arg);
    Ok(Command::App(AppCall::Open {
        path: file_arg(file)?,
        line,
        col,
    }))
}

/// Separa `:linha` e `:coluna` do fim, se o arquivo inteiro não existe.
fn location(arg: &str) -> (&str, Option<u32>, Option<u32>) {
    if Path::new(arg).is_file() {
        return (arg, None, None);
    }
    let num = |s: &str| s.parse::<u32>().ok().filter(|n| *n > 0);
    let Some((rest, last)) = arg.rsplit_once(':') else {
        return (arg, None, None);
    };
    let Some(last) = num(last) else {
        return (arg, None, None);
    };
    match rest.rsplit_once(':') {
        Some((file, line)) if num(line).is_some() && !Path::new(rest).is_file() => {
            (file, num(line), Some(last))
        }
        _ => (rest, Some(last), None),
    }
}

/// `show [arquivo|-] [--name n] [--format]`.
pub(super) fn show(args: Vec<String>) -> Result<Command, ArgsError> {
    let (mut name, mut format, mut file) = (None, false, None);
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--format" | "-f" => format = true,
            "--name" | "-n" => name = Some(it.next().ok_or(ArgsError::NoValue(arg))?),
            s if s.starts_with("--name=") => name = Some(s["--name=".len()..].to_owned()),
            s if s.starts_with('-') && s != "-" => return Err(ArgsError::UnknownOption(arg)),
            _ if file.is_some() => return Err(ArgsError::Usage(usage("show"))),
            _ => file = Some(arg),
        }
    }
    let input = match file.as_deref() {
        None | Some("-") => text_input(None),
        Some(f) => Input::File(file_arg(f)?),
    };
    Ok(Command::Show {
        input,
        name,
        format,
    })
}

/// `notify texto… [--title t]`: as palavras viram uma frase.
pub(super) fn notify(args: Vec<String>) -> Result<Command, ArgsError> {
    let (mut title, mut words) = (None, Vec::new());
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--title" | "-t" => title = Some(it.next().ok_or(ArgsError::NoValue(arg))?),
            s if s.starts_with("--title=") => title = Some(s["--title=".len()..].to_owned()),
            _ => words.push(arg),
        }
    }
    if words.is_empty() {
        return Err(ArgsError::Usage(usage("notify")));
    }
    Ok(Command::App(AppCall::Notify {
        title,
        body: words.join(" "),
    }))
}

/// `focus [sessão [aba]] [--host h]`.
pub(super) fn focus(args: Vec<String>) -> Result<Command, ArgsError> {
    let (mut host, mut words) = (None, Vec::new());
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--host" => host = Some(it.next().ok_or(ArgsError::NoValue(arg))?),
            s if s.starts_with("--host=") => host = Some(s["--host=".len()..].to_owned()),
            s if s.starts_with('-') => return Err(ArgsError::UnknownOption(arg)),
            _ => words.push(arg),
        }
    }
    if words.len() > 2 {
        return Err(ArgsError::Usage(usage("focus")));
    }
    let mut words = words.into_iter();
    Ok(Command::App(AppCall::Focus {
        host,
        session: words.next(),
        tab: words.next(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linha_e_coluna_no_fim_do_caminho() {
        assert_eq!(location("/x/a.rs:12:3"), ("/x/a.rs", Some(12), Some(3)));
        assert_eq!(location("/x/a.rs:12"), ("/x/a.rs", Some(12), None));
        assert_eq!(location("/x/a.rs"), ("/x/a.rs", None, None));
        assert_eq!(location("/x/a.rs:abc"), ("/x/a.rs:abc", None, None));
        let f = tempfile::Builder::new().suffix(":7").tempfile().unwrap();
        let s = f.path().to_string_lossy().into_owned();
        assert_eq!(location(&s), (s.as_str(), None, None));
    }
}

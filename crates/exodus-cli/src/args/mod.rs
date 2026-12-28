//! Os argumentos do `exodus`. Sem subcomando abre a janela; os
//! subcomandos estão em [`crate::api::METHODS`]. `--json` (em qualquer
//! posição) troca a saída legível por JSON, para máquina.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::api::AppCall;

mod app;
mod theme;
mod update;

pub use theme::{SkillCmd, ThemeCmd};
pub use update::UpdateCmd;

/// De onde vem o texto de uma ferramenta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    /// Da entrada padrão (sem argumento ou `-`).
    Stdin,
    /// De um arquivo.
    File(PathBuf),
    /// O próprio argumento.
    Text(String),
}

/// O que o comando pede.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Abrir a janela.
    Window {
        /// `--endpoint`: onde está o Rex (`None` = socket local padrão).
        endpoint: Option<String>,
        /// `--session`: sessão a abrir (ID ou rótulo).
        session: Option<String>,
    },
    /// `help`, `--help`, `-h`.
    Help,
    /// `--version`, `-V`.
    Version,
    /// `api [método]`: os métodos e seus parâmetros.
    Api(Option<String>),
    /// `call <método> [params]`: qualquer método do app, cru.
    Call(String, Map<String, Value>),
    /// `format`/`minify`.
    Format {
        /// O texto.
        input: Input,
        /// `--lang`.
        lang: Option<String>,
        /// Compactar em vez de formatar.
        minify: bool,
    },
    /// `jwt [token|-]`.
    Jwt(Input),
    /// `peek [texto|-]`.
    Peek(Input),
    /// `show [arquivo|-] [--name n] [--format]`: o texto vai para o
    /// cartão.
    Show {
        /// O texto.
        input: Input,
        /// `--name`: nome do rascunho.
        name: Option<String>,
        /// `--format`: formatar antes (linguagem pelo nome ou pelo texto).
        format: bool,
    },
    /// `moses routine …`: as rotinas do Moses, sem janela.
    Moses(crate::moses::MosesCmd),
    /// `notes …`: as notas, sem janela.
    Notes(crate::notes::NotesCmd),
    /// `theme check|install`: temas, sem janela (`list` e `set` são
    /// pedidos ao app).
    Theme(ThemeCmd),
    /// `skill`: a skill para agentes.
    Skill(SkillCmd),
    /// `version` e `update`: versão instalada e releases.
    Update(UpdateCmd),
    /// Um pedido ao app aberto.
    App(AppCall),
}

/// O comando e o formato da saída.
#[derive(Debug, Clone, PartialEq)]
pub struct Cli {
    /// O que fazer.
    pub command: Command,
    /// `--json`: saída para máquina.
    pub json: bool,
}

/// Por que os argumentos não valem.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ArgsError {
    /// Opção sem o valor (`--session`).
    #[error("{0} needs a value")]
    NoValue(String),
    /// Opção que o comando não tem.
    #[error("unknown option: {0}")]
    UnknownOption(String),
    /// Subcomando que não existe.
    #[error("unknown command: {0}")]
    UnknownCommand(String),
    /// Argumentos faltando ou sobrando; leva o uso do comando.
    #[error("usage: {0}")]
    Usage(&'static str),
    /// Arquivo que não existe.
    #[error("not a file: {0}")]
    NotAFile(String),
    /// `--agent` que não é um agente conhecido.
    #[error("unknown agent: {0} (claude, codex, agy, copilot or all)")]
    UnknownAgent(String),
    /// `call` com parâmetros que não são um objeto JSON.
    #[error("params must be a JSON object")]
    BadParams,
}

/// O uso de um subcomando (o de [`crate::api::METHODS`]).
pub(crate) fn usage(name: &str) -> &'static str {
    crate::api::method(name).map_or("exodus help", |m| m.usage)
}

impl Cli {
    /// Lê os argumentos (sem o nome do programa).
    pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Self, ArgsError> {
        let mut json = false;
        let mut rest = Vec::new();
        for a in args {
            if a == "--json" {
                json = true;
            } else {
                rest.push(a);
            }
        }
        let command = match rest.first().map(String::as_str) {
            Some("help" | "--help" | "-h") => Command::Help,
            Some("--version" | "-V") => Command::Version,
            Some(sub) if !sub.starts_with('-') => subcommand(sub, rest[1..].to_vec())?,
            _ => window(rest)?,
        };
        Ok(Self { command, json })
    }
}

fn subcommand(sub: &str, args: Vec<String>) -> Result<Command, ArgsError> {
    let n = args.len();
    let at = |i: usize| args.get(i).cloned();
    Ok(match sub {
        "api" if n <= 1 => Command::Api(at(0)),
        "call" if (1..=2).contains(&n) => Command::Call(args[0].clone(), call_params(at(1))?),
        "format" | "minify" => format_args(sub == "minify", args)?,
        "jwt" if n <= 1 => Command::Jwt(text_input(at(0))),
        "peek" if n <= 1 => Command::Peek(text_input(at(0))),
        "diff" if n == 2 => Command::App(AppCall::Diff {
            old: file_arg(&args[0])?,
            new: file_arg(&args[1])?,
        }),
        "status" if n == 0 => Command::App(AppCall::Status),
        "open" if n == 1 => app::open(&args[0])?,
        "show" => app::show(args)?,
        "notify" if n > 0 => app::notify(args)?,
        "tabs" | "sessions" if n == 0 => Command::App(AppCall::Tabs),
        "agents" if n == 0 => Command::App(AppCall::Agents),
        "events" if n == 0 => Command::App(AppCall::Events),
        "focus" => app::focus(args)?,
        "notes" => Command::Notes(notes(args)?),
        "moses" => crate::moses::parse(&args)?,
        "theme" | "themes" => theme::theme(&args)?,
        "skill" => theme::skill(&args)?,
        "version" if n == 0 => Command::Update(UpdateCmd::Version),
        "update" => update::update(&args)?,
        "api" | "call" | "jwt" | "peek" | "diff" | "status" | "open" | "notify" | "tabs"
        | "sessions" | "agents" | "events" | "version" => {
            return Err(ArgsError::Usage(usage(sub)));
        }
        other => return Err(ArgsError::UnknownCommand(other.to_owned())),
    })
}

/// `notes [list | search <palavras> | show <id> | new <título> [-|arquivo]
/// | append <id> <texto…|->]`.
fn notes(args: Vec<String>) -> Result<crate::notes::NotesCmd, ArgsError> {
    use crate::notes::NotesCmd;
    let bad = || ArgsError::Usage(usage("notes"));
    let rest = args.get(1..).unwrap_or_default();
    let words = || rest.join(" ");
    let one = || match rest {
        [x] => Ok(x.clone()),
        _ => Err(bad()),
    };
    Ok(match args.first().map(String::as_str) {
        None | Some("list") if rest.is_empty() => NotesCmd::List,
        Some("search") if !rest.is_empty() => NotesCmd::Search(words()),
        Some("show") => NotesCmd::Show(one()?),
        Some("new") => match rest {
            [title] => NotesCmd::New {
                title: title.clone(),
                body: None,
            },
            [title, src] => NotesCmd::New {
                title: title.clone(),
                body: Some(body_input(src)?),
            },
            _ => return Err(bad()),
        },
        Some("append") => match rest {
            [id, src] if src == "-" => NotesCmd::Append {
                id: id.clone(),
                text: Input::Stdin,
            },
            [id, text @ ..] if !text.is_empty() => NotesCmd::Append {
                id: id.clone(),
                text: Input::Text(text.join(" ")),
            },
            _ => return Err(bad()),
        },
        _ => return Err(bad()),
    })
}

/// O corpo de uma nota nova: `-` (entrada padrão) ou um arquivo.
fn body_input(src: &str) -> Result<Input, ArgsError> {
    if src == "-" {
        Ok(Input::Stdin)
    } else {
        Ok(Input::File(file_arg(src)?))
    }
}

/// `--endpoint`/`-e` e `--session`/`-s`, com valor separado ou `=`.
fn window(args: Vec<String>) -> Result<Command, ArgsError> {
    let (mut endpoint, mut session) = (None, None);
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        let (flag, inline) = match arg.split_once('=') {
            Some((f, v)) => (f.to_owned(), Some(v.to_owned())),
            None => (arg, None),
        };
        let slot = match flag.as_str() {
            "--endpoint" | "-e" => &mut endpoint,
            "--session" | "-s" => &mut session,
            _ => return Err(ArgsError::UnknownOption(flag)),
        };
        let value = inline.or_else(|| it.next());
        *slot = Some(value.ok_or(ArgsError::NoValue(flag))?);
    }
    Ok(Command::Window { endpoint, session })
}

/// `format [arquivo|-] [--lang X] [--minify]`.
fn format_args(mut minify: bool, args: Vec<String>) -> Result<Command, ArgsError> {
    let (mut lang, mut file) = (None, None);
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--minify" | "-m" => minify = true,
            "--lang" | "-l" => lang = Some(it.next().ok_or(ArgsError::NoValue(arg))?),
            s if s.starts_with("--lang=") => lang = Some(s["--lang=".len()..].to_owned()),
            s if s.starts_with('-') && s != "-" => return Err(ArgsError::UnknownOption(arg)),
            _ if file.is_some() => return Err(ArgsError::Usage(usage("format"))),
            _ => file = Some(arg),
        }
    }
    let input = match file.as_deref() {
        None | Some("-") => Input::Stdin,
        Some(f) => Input::File(file_arg(f)?),
    };
    Ok(Command::Format {
        input,
        lang,
        minify,
    })
}

/// Um texto no argumento, ou a entrada padrão.
pub(crate) fn text_input(arg: Option<String>) -> Input {
    match arg {
        None => Input::Stdin,
        Some(a) if a == "-" => Input::Stdin,
        Some(a) => Input::Text(a),
    }
}

/// Os parâmetros do `call`: um objeto JSON, ou nada.
fn call_params(arg: Option<String>) -> Result<Map<String, Value>, ArgsError> {
    let Some(text) = arg else {
        return Ok(Map::new());
    };
    parse_params(&text)
}

/// Um objeto JSON de parâmetros.
pub fn parse_params(text: &str) -> Result<Map<String, Value>, ArgsError> {
    match serde_json::from_str(text) {
        Ok(Value::Object(m)) => Ok(m),
        _ => Err(ArgsError::BadParams),
    }
}

/// Um arquivo que precisa existir; vira caminho absoluto.
pub(crate) fn file_arg(arg: &str) -> Result<PathBuf, ArgsError> {
    let path = std::path::absolute(Path::new(arg)).map_err(|_| ArgsError::NotAFile(arg.into()))?;
    if !path.is_file() {
        return Err(ArgsError::NotAFile(arg.to_owned()));
    }
    Ok(path)
}

#[cfg(test)]
mod tests;

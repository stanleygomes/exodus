//! Roda um subcomando: ferramenta local, pedido ao Exodus aberto ou a
//! lista da API. Saída na stdout; erro na stderr com código 1.

use std::io::{Read as _, Write as _};

use exodus_cli::api::{self, AppCall, Runs};
use exodus_cli::args::{Cli, Command, Input};
use exodus_cli::client::{self, ClientError};
use exodus_cli::protocol::Request;
use exodus_cli::tools::{self, ToolError};
use serde_json::{Value, json};

use super::Flow;
use crate::git_panel::history::{from_now, local_time, now};

/// Uma falha: código de saída e mensagem para a stderr.
pub(super) struct Fail(pub(super) u8, pub(super) String);

pub(super) type Done = Result<String, Fail>;

impl From<ClientError> for Fail {
    fn from(e: ClientError) -> Self {
        let msg = match e {
            ClientError::NotRunning => t!("cli.not_running").to_owned(),
            ClientError::BadReply => t!("cli.bad_reply").to_owned(),
            ClientError::Io(e) => t!("cli.io", error = e),
            ClientError::Api(e) => t!("cli.api_error", error = e),
        };
        Self(1, msg)
    }
}

impl From<ToolError> for Fail {
    fn from(e: ToolError) -> Self {
        let msg = match e {
            ToolError::NoLang => t!("cli.format.no_lang").to_owned(),
            ToolError::BadLang(l) => t!("cli.format.bad_lang", lang = l),
            ToolError::NoMinify => t!("cli.format.no_minify").to_owned(),
            ToolError::Format(e) => crate::i18n::core_text::format_error(&e),
            ToolError::Jwt(_) => t!("cli.jwt_invalid").to_owned(),
        };
        Self(1, msg)
    }
}

/// Roda o comando e diz o que o `main` faz depois.
#[must_use]
pub fn run(cli: Cli) -> Flow {
    let json = cli.json;
    let done = match cli.command {
        Command::Window { endpoint, session } => return Flow::Window { endpoint, session },
        Command::Help => Ok(super::help().to_owned()),
        Command::Version => Ok(format!("exodus {}", env!("CARGO_PKG_VERSION"))), // no-i18n: saída de máquina
        Command::Api(name) => api_list(name.as_deref(), json),
        Command::Call(method, params) => raw_call(&Request::new(&method, params)),
        Command::Format {
            input,
            lang,
            minify,
        } => format(&input, lang.as_deref(), minify),
        Command::Jwt(input) => jwt(&input, json),
        Command::Peek(input) => peek(&input, json),
        Command::Notes(cmd) => super::notes::run(&cmd, json),
        Command::Moses(cmd) => super::moses::run(&cmd, json),
        Command::Theme(cmd) => super::theme::run(&cmd, json),
        Command::Skill(cmd) => super::theme::skill(&cmd, json),
        Command::Update(cmd) => super::update::run(&cmd, json),
        Command::Show {
            input,
            name,
            format,
        } => return show(&input, name, format, json),
        Command::App(call @ (AppCall::Diff { .. } | AppCall::Open { .. })) => {
            return deliver(call, json);
        }
        Command::App(AppCall::Status) => return status(json),
        Command::App(AppCall::Events) => events(json),
        Command::App(call) => app_call(&call, json),
    };
    finish(done)
}

/// Escreve o resultado ou o erro e dá o código.
fn finish(done: Done) -> Flow {
    let (code, text, err) = match done {
        Ok(text) => (0, text, false),
        Err(Fail(code, text)) => (code, text, true),
    };
    let written = if err {
        writeln!(std::io::stderr().lock(), "exodus: {text}") // no-i18n: prefixo do binário
    } else if text.is_empty() || text.ends_with('\n') {
        write!(std::io::stdout().lock(), "{text}")
    } else {
        writeln!(std::io::stdout().lock(), "{text}")
    };
    // Saída fechada (`| head`): não é erro de quem pediu.
    let _ = written;
    Flow::Exit(code)
}

/// O texto de uma ferramenta e a extensão do arquivo, se veio de um.
pub(super) fn read(input: &Input) -> Result<(String, Option<String>), Fail> {
    let io = |e: std::io::Error| Fail(1, t!("cli.io", error = e));
    match input {
        Input::Text(t) => Ok((t.clone(), None)),
        Input::Stdin => {
            let mut s = String::new();
            std::io::stdin().read_to_string(&mut s).map_err(io)?;
            Ok((s, None))
        }
        Input::File(path) => {
            let text = std::fs::read_to_string(path).map_err(io)?;
            let ext = path.extension().map(|e| e.to_string_lossy().into_owned());
            Ok((text, ext))
        }
    }
}

fn format(input: &Input, lang: Option<&str>, minify: bool) -> Done {
    let (text, ext) = read(input)?;
    let lang = tools::pick_lang(lang, ext.as_deref(), &text)?;
    Ok(tools::format_text(lang, &text, minify)?)
}

fn jwt(input: &Input, json: bool) -> Done {
    let (text, _) = read(input)?;
    if json {
        return Ok(pretty(&tools::jwt_json(&text)?));
    }
    let token = exodus_core::format::jwt::decode(&text).map_err(ToolError::from)?;
    Ok(crate::readable::jwt_text(&token, now()))
}

fn peek(input: &Input, json: bool) -> Done {
    let (text, _) = read(input)?;
    let found = tools::peek_json(&text);
    if json {
        return Ok(pretty(&Value::Array(found)));
    }
    if found.is_empty() {
        return Err(Fail(1, t!("cli.peek.nothing").to_owned()));
    }
    Ok(found.iter().map(peek_line).collect::<Vec<_>>().join("\n"))
}

/// Uma descoberta do `peek` em uma linha (ou mais, nos parâmetros).
fn peek_line(v: &Value) -> String {
    let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default();
    let dated = |secs: i64| (local_time(secs).unwrap_or_default(), from_now(secs, now()));
    match s("kind") {
        "jwt" => t!("cli.peek.jwt").to_owned(),
        "json" => t!("cli.peek.json").to_owned(),
        "uuid" => {
            let version = v["version"].as_u64().unwrap_or_default();
            match v["unix_ms"].as_i64().map(|ms| dated(ms / 1_000)) {
                Some((date, when)) => t!(
                    "terminal.selection.uuid_time",
                    version = version,
                    date = date,
                    when = when
                ),
                None => t!("terminal.selection.uuid", version = version),
            }
        }
        "timestamp" => {
            let (date, when) = dated(v["unix"].as_i64().unwrap_or_default());
            t!("terminal.selection.timestamp", date = date, when = when)
        }
        "base64" => t!("terminal.selection.base64", text = s("decoded")),
        "url_encoded" => t!("terminal.selection.url", text = s("decoded")),
        _ => url_params(v),
    }
}

fn url_params(v: &Value) -> String {
    let mut out = v["base"].as_str().unwrap_or_default().to_owned();
    if let Some(params) = v["params"].as_object() {
        for (k, val) in params {
            out.push_str(&format!("\n  {k} = {}", val.as_str().unwrap_or_default())); // no-i18n: chave = valor
        }
    }
    out
}

pub(super) fn pretty(v: &Value) -> String {
    serde_json::to_string_pretty(v).unwrap_or_default()
}

/// `exodus call`: o resultado cru, em JSON.
fn raw_call(req: &Request) -> Done {
    Ok(pretty(&client::call(req)?))
}

/// Pedidos que abrem o Exodus se ele está fechado (`diff`, `open`,
/// `show`): com ele aberto vão pelo socket; senão abrem a janela com o
/// pedido na fila.
fn deliver(call: AppCall, json: bool) -> Flow {
    match client::call(&call.request()) {
        Ok(v) if json => finish(Ok(pretty(&v))),
        Ok(_) => Flow::Exit(0),
        Err(ClientError::NotRunning) => {
            crate::ipc::queue(call);
            Flow::Window {
                endpoint: None,
                session: None,
            }
        }
        Err(e) => finish(Err(e.into())),
    }
}

/// `show`: o texto (formatado, se pedido) vai para o cartão.
fn show(input: &Input, name: Option<String>, format: bool, json: bool) -> Flow {
    let text = match read(input).and_then(|(text, ext)| {
        if !format {
            return Ok(text);
        }
        let ext = name
            .as_deref()
            .and_then(|n| n.rsplit_once('.'))
            .map(|(_, e)| e)
            .or(ext.as_deref());
        let lang = tools::pick_lang(None, ext, &text)?;
        Ok(tools::format_text(lang, &text, false)?)
    }) {
        Ok(text) => text,
        Err(fail) => return finish(Err(fail)),
    };
    if text.len() >= exodus_cli::protocol::MAX_LINE - 4096 {
        return finish(Err(Fail(1, t!("cli.too_big").to_owned())));
    }
    deliver(AppCall::Show { text, name }, json)
}

/// Um pedido que só faz sentido com o Exodus aberto.
fn app_call(call: &AppCall, json: bool) -> Done {
    let v = client::call(&call.request())?;
    match call {
        AppCall::Tabs if !json => return Ok(super::render::tabs(&v)),
        AppCall::Agents if !json => return Ok(super::render::agents(&v)),
        AppCall::Focus { .. } if !json => return Ok(String::new()),
        AppCall::Themes if !json => return Ok(super::theme::list(&v)),
        AppCall::SetTheme { .. } if !json => return Ok(super::theme::set(&v)),
        _ => {}
    }
    Ok(if json || !v.is_null() {
        pretty(&v)
    } else {
        String::new()
    })
}

/// `events`: uma linha por evento até o app fechar (ou a saída).
fn events(json: bool) -> Done {
    let mut out = std::io::stdout().lock();
    client::subscribe(|line| {
        let text = match serde_json::from_str::<Value>(line) {
            Ok(v) if !json => super::render::event(&v),
            _ => line.to_owned(),
        };
        writeln!(out, "{text}").and_then(|()| out.flush()).is_ok()
    })?;
    Ok(String::new())
}

/// `status`: fechado também responde, com código 1.
fn status(json: bool) -> Flow {
    let done = match client::call(&AppCall::Status.request()) {
        Ok(v) if json => Ok(pretty(&json!({ "running": true, "app": v }))),
        Ok(v) => Ok(t!(
            "cli.status_open",
            version = v["version"].as_str().unwrap_or_default(),
            pid = v["pid"]
        )),
        Err(ClientError::NotRunning) if json => {
            finish(Ok(pretty(&json!({ "running": false }))));
            return Flow::Exit(1);
        }
        Err(e) => Err(e.into()),
    };
    finish(done)
}

/// `exodus api [método]`.
fn api_list(name: Option<&str>, json: bool) -> Done {
    let methods: Vec<&api::Method> = match name {
        None => api::METHODS.iter().collect(),
        Some(n) => vec![api::method(n).ok_or_else(|| Fail(1, t!("cli.api_unknown", method = n)))?],
    };
    if json {
        return Ok(pretty(&Value::Array(
            methods.into_iter().map(api::describe).collect(),
        )));
    }
    let mut out = String::new();
    for (runs, title) in [
        (Runs::App, t!("cli.api_app")),
        (Runs::Local, t!("cli.api_local")),
    ] {
        let group: Vec<_> = methods.iter().filter(|m| m.runs == runs).collect();
        if group.is_empty() {
            continue;
        }
        out.push_str(&format!("{title}\n"));
        for m in group {
            out.push_str(&format!(
                "  {:<8} {}\n           {}\n",
                m.name, m.usage, m.doc
            ));
            for p in m.params {
                let opt = if p.required { "" } else { "?" };
                out.push_str(&format!(
                    "           · {}{opt}: {} — {}\n",
                    p.name, p.kind, p.doc
                )); // no-i18n: formato
            }
        }
    }
    Ok(out)
}

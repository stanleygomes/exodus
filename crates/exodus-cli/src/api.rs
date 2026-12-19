//! Os métodos da API: os pedidos que o Exodus aberto atende ([`AppCall`])
//! e a descrição de todos ([`METHODS`], o que `exodus api` mostra),
//! inclusive as ferramentas locais, que não precisam do app.
//!
//! As descrições são o contrato da API, em inglês como o `rex api`.

use std::path::PathBuf;

use serde_json::{Map, Value, json};

use crate::protocol::{ApiError, ErrorCode, Request};

/// Um pedido para o Exodus aberto, já validado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppCall {
    /// Compara `old` com `new` (caminhos absolutos): `new` abre no cartão.
    Diff {
        /// O lado antigo.
        old: PathBuf,
        /// O lado novo (o arquivo que abre no editor do cartão).
        new: PathBuf,
    },
    /// O app está aberto? Versão e processo.
    Status,
}

impl AppCall {
    /// O nome do método.
    #[must_use]
    pub fn method(&self) -> &'static str {
        match self {
            Self::Diff { .. } => "diff",
            Self::Status => "status",
        }
    }

    /// Os parâmetros no fio.
    #[must_use]
    pub fn params(&self) -> Map<String, Value> {
        let v = match self {
            Self::Diff { old, new } => json!({
                "old": old.to_string_lossy(),
                "new": new.to_string_lossy(),
            }),
            Self::Status => json!({}),
        };
        match v {
            Value::Object(m) => m,
            _ => Map::new(),
        }
    }

    /// O pedido no fio.
    #[must_use]
    pub fn request(&self) -> Request {
        Request::new(self.method(), self.params())
    }

    /// Valida um pedido que chegou.
    pub fn from_request(req: &Request) -> Result<Self, ApiError> {
        let p = &req.params;
        match req.method.as_str() {
            "diff" => Ok(Self::Diff {
                old: abs_path(p, "old")?,
                new: abs_path(p, "new")?,
            }),
            "status" => Ok(Self::Status),
            other => Err(ApiError::new(
                ErrorCode::UnknownMethod,
                format!("unknown method: {other} (see `exodus api`)"),
            )),
        }
    }
}

/// Um texto obrigatório.
fn string(p: &Map<String, Value>, key: &str) -> Result<String, ApiError> {
    match p.get(key) {
        Some(Value::String(s)) => Ok(s.clone()),
        Some(_) => Err(ApiError::bad_params(format!("{key} must be a string"))),
        None => Err(ApiError::bad_params(format!("missing {key}"))),
    }
}

/// Um caminho absoluto obrigatório.
fn abs_path(p: &Map<String, Value>, key: &str) -> Result<PathBuf, ApiError> {
    let path = PathBuf::from(string(p, key)?);
    if path.is_absolute() {
        Ok(path)
    } else {
        Err(ApiError::bad_params(format!(
            "{key} must be an absolute path"
        )))
    }
}

/// Onde um método roda.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Runs {
    /// No Exodus aberto, pelo socket (ou `exodus call`).
    App,
    /// No próprio comando, sem janela.
    Local,
}

/// Um parâmetro de um método.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Param {
    /// O nome no fio.
    pub name: &'static str,
    /// O tipo JSON (`"string"`, `"integer"`…).
    pub kind: &'static str,
    /// Obrigatório.
    pub required: bool,
    /// O que é.
    pub doc: &'static str,
}

/// Um método da API.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Method {
    /// O nome (`"diff"`).
    pub name: &'static str,
    /// Onde roda.
    pub runs: Runs,
    /// O comando equivalente.
    pub usage: &'static str,
    /// O que faz e o que devolve.
    pub doc: &'static str,
    /// Os parâmetros (vazio nos locais: eles leem argumentos).
    pub params: &'static [Param],
}

const fn req(name: &'static str, kind: &'static str, doc: &'static str) -> Param {
    Param {
        name,
        kind,
        required: true,
        doc,
    }
}

/// Todos os métodos, na ordem do `exodus api`.
pub const METHODS: &[Method] = &[
    Method {
        name: "status",
        runs: Runs::App,
        usage: "exodus status",
        doc: "Whether Exodus is open. Returns {version, pid}.",
        params: &[],
    },
    Method {
        name: "diff",
        runs: Runs::App,
        usage: "exodus diff <old> <new>",
        doc: "Compare two files: new opens in the side card with the diff against old. \
              Opens Exodus if it is closed.",
        params: &[
            req("old", "string", "absolute path of the old side"),
            req("new", "string", "absolute path of the new side"),
        ],
    },
    Method {
        name: "format",
        runs: Runs::Local,
        usage: "exodus format [file|-] [--lang <lang>] [--minify]",
        doc: "Format JSON, YAML, CSS, SCSS, Less, HTML or XML to stdout. The language comes \
              from the extension or --lang. Exit 1 with line:column on a syntax error.",
        params: &[],
    },
    Method {
        name: "jwt",
        runs: Runs::Local,
        usage: "exodus jwt [token|-]",
        doc: "Decode a JWT (signature not verified). Returns {header, payload, times, \
              expired}.",
        params: &[],
    },
    Method {
        name: "peek",
        runs: Runs::Local,
        usage: "exodus peek [text|-]",
        doc: "Say what a text is and decode it: JWT, JSON, UUID, Unix timestamp, Base64, \
              URL. Returns a list of {kind, …}.",
        params: &[],
    },
];

/// Um método pelo nome.
#[must_use]
pub fn method(name: &str) -> Option<&'static Method> {
    METHODS.iter().find(|m| m.name == name)
}

/// A descrição de um método em JSON (`exodus api --json`).
#[must_use]
pub fn describe(m: &Method) -> Value {
    let params: Vec<Value> = m
        .params
        .iter()
        .map(|p| json!({ "name": p.name, "type": p.kind, "required": p.required, "doc": p.doc }))
        .collect();
    let runs = match m.runs {
        Runs::App => "app",
        Runs::Local => "local",
    };
    json!({ "name": m.name, "runs": runs, "usage": m.usage, "doc": m.doc, "params": params })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn todo_metodo_do_app_esta_na_lista() {
        let calls = [
            AppCall::Diff {
                old: "/a".into(),
                new: "/b".into(),
            },
            AppCall::Status,
        ];
        for call in calls {
            let m = method(call.method()).unwrap();
            assert_eq!(m.runs, Runs::App);
            assert_eq!(AppCall::from_request(&call.request()), Ok(call));
        }
    }

    #[test]
    fn valida_os_argumentos_do_pedido() {
        let req = |s: &str| Request::decode(s).unwrap();
        let bad =
            AppCall::from_request(&req(r#"{"method":"diff","params":{"old":"a","new":"/b"}}"#));
        assert_eq!(bad.unwrap_err().code, ErrorCode::BadParams);
        let bad = AppCall::from_request(&req(r#"{"method":"diff","params":{"old":1}}"#));
        assert_eq!(bad.unwrap_err().code, ErrorCode::BadParams);
        let bad = AppCall::from_request(&req(r#"{"method":"nada"}"#));
        assert_eq!(bad.unwrap_err().code, ErrorCode::UnknownMethod);
    }
}

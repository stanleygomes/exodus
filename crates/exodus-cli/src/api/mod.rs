//! Os métodos da API: os pedidos que o Exodus aberto atende ([`AppCall`])
//! e a descrição de todos ([`METHODS`], o que `exodus api` mostra),
//! inclusive as ferramentas locais, que não precisam do app.

mod docs;
mod fields;

use std::path::PathBuf;

use serde_json::{Map, Value};

pub use docs::{METHODS, Method, Param, Runs, describe, method};
use fields::{Builder, abs_path, opt_string, opt_u32, string};

use crate::protocol::{ApiError, ErrorCode, Request};

/// Um pedido para o Exodus aberto, já validado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppCall {
    /// O app está aberto? Versão e processo.
    Status,
    /// Compara `old` com `new` (caminhos absolutos): `new` abre no cartão.
    Diff {
        /// O lado antigo.
        old: PathBuf,
        /// O lado novo (o arquivo que abre no editor do cartão).
        new: PathBuf,
    },
    /// Abre um arquivo no editor do cartão, opcionalmente numa posição.
    Open {
        /// Caminho absoluto.
        path: PathBuf,
        /// Linha (desde 1).
        line: Option<u32>,
        /// Coluna (desde 1).
        col: Option<u32>,
    },
    /// Mostra um texto no cartão, num rascunho novo.
    Show {
        /// O texto.
        text: String,
        /// Nome do rascunho (a extensão escolhe o realce: `saida.json`).
        name: Option<String>,
    },
    /// Uma notificação do sistema em nome do Exodus.
    Notify {
        /// Título (padrão: "Exodus").
        title: Option<String>,
        /// O texto.
        body: String,
    },
}

impl AppCall {
    /// O nome do método.
    #[must_use]
    pub fn method(&self) -> &'static str {
        match self {
            Self::Status => "status",
            Self::Diff { .. } => "diff",
            Self::Open { .. } => "open",
            Self::Show { .. } => "show",
            Self::Notify { .. } => "notify",
        }
    }

    /// Os parâmetros no fio.
    #[must_use]
    pub fn params(&self) -> Map<String, Value> {
        let b = Builder::default();
        match self {
            Self::Status => b,
            Self::Diff { old, new } => b.path("old", old).path("new", new),
            Self::Open { path, line, col } => {
                b.path("path", path).opt("line", *line).opt("col", *col)
            }
            Self::Show { text, name } => b.put("text", text.as_str()).opt("name", name.clone()),
            Self::Notify { title, body } => {
                b.opt("title", title.clone()).put("body", body.as_str())
            }
        }
        .done()
    }

    /// O pedido no fio.
    #[must_use]
    pub fn request(&self) -> Request {
        Request::new(self.method(), self.params())
    }

    /// Valida um pedido que chegou.
    pub fn from_request(req: &Request) -> Result<Self, ApiError> {
        let p = &req.params;
        Ok(match req.method.as_str() {
            "status" => Self::Status,
            "diff" => Self::Diff {
                old: abs_path(p, "old")?,
                new: abs_path(p, "new")?,
            },
            "open" => Self::Open {
                path: abs_path(p, "path")?,
                line: opt_u32(p, "line")?,
                col: opt_u32(p, "col")?,
            },
            "show" => Self::Show {
                text: string(p, "text")?,
                name: opt_string(p, "name")?,
            },
            "notify" => Self::Notify {
                title: opt_string(p, "title")?,
                body: string(p, "body")?,
            },
            other => {
                return Err(ApiError::new(
                    ErrorCode::UnknownMethod,
                    format!("unknown method: {other} (see `exodus api`)"),
                ));
            }
        })
    }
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
            AppCall::Open {
                path: "/a".into(),
                line: Some(3),
                col: None,
            },
            AppCall::Show {
                text: "oi".into(),
                name: Some("x.json".into()),
            },
            AppCall::Notify {
                title: None,
                body: "pronto".into(),
            },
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
        let bad =
            AppCall::from_request(&req(r#"{"method":"open","params":{"path":"/a","line":0}}"#));
        assert_eq!(bad.unwrap_err().code, ErrorCode::BadParams);
        let bad = AppCall::from_request(&req(r#"{"method":"notify","params":{}}"#));
        assert_eq!(bad.unwrap_err().code, ErrorCode::BadParams);
        let bad = AppCall::from_request(&req(r#"{"method":"nada"}"#));
        assert_eq!(bad.unwrap_err().code, ErrorCode::UnknownMethod);
    }
}

//! O fio do socket do Exodus aberto: uma linha JSON por pedido, uma por
//! resposta, na mesma conexão (várias em sequência valem).
//!
//! ```text
//! → {"id": 1, "method": "diff", "params": {"old": "/a", "new": "/b"}}
//! ← {"id": 1, "result": null}
//! ← {"id": 1, "error": {"code": "bad_params", "message": "…"}}
//! ```
//!
//! `id` é opcional e volta igual; `params` ausente vale `{}`. O socket é
//! `$XDG_RUNTIME_DIR/exodus/app.sock`, numa pasta só do usuário (0700).

use serde_json::{Map, Value, json};

/// Tamanho máximo de uma linha de pedido.
pub const MAX_LINE: usize = 1024 * 1024;

/// Por que um pedido falhou (campo `error.code`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {
    /// A linha não é JSON com `method`.
    Parse,
    /// Método que o app não conhece.
    UnknownMethod,
    /// Parâmetro faltando ou do tipo errado.
    BadParams,
    /// O app entendeu e não conseguiu (aba que não existe…).
    Failed,
    /// O app não respondeu a tempo.
    Timeout,
}

impl ErrorCode {
    /// O nome no fio.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Parse => "parse_error",
            Self::UnknownMethod => "unknown_method",
            Self::BadParams => "bad_params",
            Self::Failed => "failed",
            Self::Timeout => "timeout",
        }
    }

    fn from_wire(s: &str) -> Self {
        match s {
            "parse_error" => Self::Parse,
            "unknown_method" => Self::UnknownMethod,
            "bad_params" => Self::BadParams,
            "timeout" => Self::Timeout,
            _ => Self::Failed,
        }
    }
}

/// O erro de uma resposta. A mensagem é para quem lê o log (inglês, fixa):
/// quem decide é o código.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{}: {message}", code.as_str())]
pub struct ApiError {
    /// O tipo do erro.
    pub code: ErrorCode,
    /// Detalhe.
    pub message: String,
}

impl ApiError {
    /// Um erro com código e detalhe.
    #[must_use]
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    /// Parâmetro errado.
    #[must_use]
    pub fn bad_params(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::BadParams, message)
    }

    /// O app não conseguiu.
    #[must_use]
    pub fn failed(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Failed, message)
    }
}

/// Um pedido.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    /// Volta igual na resposta (`null` sem `id`).
    pub id: Value,
    /// O método (`"diff"`).
    pub method: String,
    /// Os parâmetros (sempre um objeto).
    pub params: Map<String, Value>,
}

impl Request {
    /// Um pedido sem `id`.
    #[must_use]
    pub fn new(method: &str, params: Map<String, Value>) -> Self {
        Self {
            id: Value::Null,
            method: method.to_owned(),
            params,
        }
    }

    /// A linha JSON (sem o `\n`).
    #[must_use]
    pub fn encode(&self) -> String {
        json!({ "id": self.id, "method": self.method, "params": self.params }).to_string()
    }

    /// Lê uma linha. O erro já vem pronto para responder.
    pub fn decode(line: &str) -> Result<Self, (Value, ApiError)> {
        let parse = |m: &str| (Value::Null, ApiError::new(ErrorCode::Parse, m));
        let v: Value = serde_json::from_str(line).map_err(|e| parse(&e.to_string()))?;
        let Value::Object(mut obj) = v else {
            return Err(parse("request must be an object"));
        };
        let id = obj.remove("id").unwrap_or(Value::Null);
        let Some(Value::String(method)) = obj.remove("method") else {
            return Err((id, ApiError::new(ErrorCode::Parse, "missing method")));
        };
        let params = match obj.remove("params") {
            None | Some(Value::Null) => Map::new(),
            Some(Value::Object(p)) => p,
            Some(_) => return Err((id, ApiError::bad_params("params must be an object"))),
        };
        Ok(Self { id, method, params })
    }
}

/// A linha de resposta (sem o `\n`).
#[must_use]
pub fn encode_reply(id: &Value, result: &Result<Value, ApiError>) -> String {
    match result {
        Ok(v) => json!({ "id": id, "result": v }),
        Err(e) => json!({
            "id": id,
            "error": { "code": e.code.as_str(), "message": e.message },
        }),
    }
    .to_string()
}

/// Lê uma linha de resposta; `None` se não é uma.
#[must_use]
pub fn decode_reply(line: &str) -> Option<Result<Value, ApiError>> {
    let v: Value = serde_json::from_str(line).ok()?;
    if let Some(err) = v.get("error") {
        let code = ErrorCode::from_wire(err.get("code")?.as_str()?);
        let message = err.get("message").and_then(Value::as_str).unwrap_or("");
        return Some(Err(ApiError::new(code, message)));
    }
    Some(Ok(v.get("result")?.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ida_e_volta() {
        let mut p = Map::new();
        p.insert("old".into(), json!("/a"));
        let r = Request::new("diff", p);
        assert_eq!(Request::decode(&r.encode()), Ok(r));
        let ok = encode_reply(&json!(7), &Ok(json!({"x": 1})));
        assert_eq!(decode_reply(&ok), Some(Ok(json!({"x": 1}))));
        let err = encode_reply(&json!(7), &Err(ApiError::bad_params("no")));
        assert_eq!(decode_reply(&err), Some(Err(ApiError::bad_params("no"))));
    }

    #[test]
    fn id_e_params_opcionais() {
        let r = Request::decode(r#"{"method":"status"}"#).unwrap();
        assert_eq!((r.id, r.params.len()), (Value::Null, 0));
        let r = Request::decode(r#"{"id":"a","method":"x","params":null}"#).unwrap();
        assert_eq!(r.id, json!("a"));
    }

    #[test]
    fn recusa_lixo_com_o_id() {
        assert_eq!(
            Request::decode("nada").unwrap_err().1.code,
            ErrorCode::Parse
        );
        let (id, e) = Request::decode(r#"{"id":3,"method":"x","params":[]}"#).unwrap_err();
        assert_eq!((id, e.code), (json!(3), ErrorCode::BadParams));
        let (id, e) = Request::decode(r#"{"id":4}"#).unwrap_err();
        assert_eq!((id, e.code), (json!(4), ErrorCode::Parse));
    }
}

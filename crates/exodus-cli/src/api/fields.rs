//! Lendo e escrevendo os campos de `params`.

use std::path::PathBuf;

use serde_json::{Map, Value};

use crate::protocol::ApiError;

/// Os parâmetros de um pedido.
pub(crate) type Params = Map<String, Value>;

/// Um texto obrigatório.
pub(crate) fn string(p: &Params, key: &str) -> Result<String, ApiError> {
    opt_string(p, key)?.ok_or_else(|| ApiError::bad_params(format!("missing {key}")))
}

/// Um texto opcional.
pub(crate) fn opt_string(p: &Params, key: &str) -> Result<Option<String>, ApiError> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(ApiError::bad_params(format!("{key} must be a string"))),
    }
}

/// Um inteiro positivo opcional (linha, coluna).
pub(crate) fn opt_u32(p: &Params, key: &str) -> Result<Option<u32>, ApiError> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| *n > 0)
            .map(Some)
            .ok_or_else(|| ApiError::bad_params(format!("{key} must be a positive integer"))),
    }
}

/// Um booleano opcional.
pub(crate) fn opt_bool(p: &Params, key: &str) -> Result<Option<bool>, ApiError> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        Some(_) => Err(ApiError::bad_params(format!("{key} must be a boolean"))),
    }
}

/// Um caminho absoluto obrigatório.
pub(crate) fn abs_path(p: &Params, key: &str) -> Result<PathBuf, ApiError> {
    let path = PathBuf::from(string(p, key)?);
    if path.is_absolute() {
        Ok(path)
    } else {
        Err(ApiError::bad_params(format!(
            "{key} must be an absolute path"
        )))
    }
}

/// Monta `params`, deixando de fora os `None`.
#[derive(Default)]
pub(crate) struct Builder(Params);

impl Builder {
    /// Um campo.
    pub(crate) fn put(mut self, key: &str, v: impl Into<Value>) -> Self {
        self.0.insert(key.to_owned(), v.into());
        self
    }

    /// Um campo opcional.
    pub(crate) fn opt(self, key: &str, v: Option<impl Into<Value>>) -> Self {
        match v {
            Some(v) => self.put(key, v),
            None => self,
        }
    }

    /// Um caminho.
    pub(crate) fn path(self, key: &str, p: &std::path::Path) -> Self {
        self.put(key, p.to_string_lossy().into_owned())
    }

    /// Os parâmetros prontos.
    pub(crate) fn done(self) -> Params {
        self.0
    }
}

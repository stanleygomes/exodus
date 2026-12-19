//! O lado do comando no socket do Exodus aberto ([`crate::protocol`]).

use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

use serde_json::Value;

use crate::protocol::{self, ApiError, Request};

/// Espera pela resposta do app.
pub const TIMEOUT: Duration = Duration::from_secs(5);

/// Por que uma chamada não deu resultado.
#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    /// Não há Exodus aberto escutando (ou não há `XDG_RUNTIME_DIR`).
    #[error("Exodus is not open")]
    NotRunning,
    /// A conexão caiu ou não respondeu.
    #[error(transparent)]
    Io(#[from] io::Error),
    /// O app respondeu algo que não é uma resposta.
    #[error("bad reply from Exodus")]
    BadReply,
    /// O app recusou ou falhou.
    #[error(transparent)]
    Api(#[from] ApiError),
}

/// Onde o app escuta; `None` sem `XDG_RUNTIME_DIR`.
#[must_use]
pub fn socket_path() -> Option<PathBuf> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty())?;
    Some(PathBuf::from(dir).join("exodus").join("app.sock"))
}

/// Conecta no app aberto.
pub fn connect() -> Result<UnixStream, ClientError> {
    let path = socket_path().ok_or(ClientError::NotRunning)?;
    let s = UnixStream::connect(path).map_err(|_| ClientError::NotRunning)?;
    s.set_write_timeout(Some(TIMEOUT))?;
    Ok(s)
}

/// Manda um pedido e espera a resposta.
pub fn call(req: &Request) -> Result<Value, ClientError> {
    let s = connect()?;
    s.set_read_timeout(Some(TIMEOUT))?;
    writeln!(&s, "{}", req.encode())?;
    let mut line = String::new();
    BufReader::new(&s).read_line(&mut line)?;
    match protocol::decode_reply(&line) {
        Some(Ok(v)) => Ok(v),
        Some(Err(e)) => Err(ClientError::Api(e)),
        None => Err(ClientError::BadReply),
    }
}

/// Assina os eventos ([`crate::api::AppCall::Events`]): cada linha vai
/// para `on_event` até ela devolver `false` ou a conexão cair.
pub fn subscribe(mut on_event: impl FnMut(&str) -> bool) -> Result<(), ClientError> {
    let s = connect()?;
    s.set_read_timeout(Some(TIMEOUT))?;
    writeln!(&s, "{}", crate::api::AppCall::Events.request().encode())?;
    let mut reader = BufReader::new(&s);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    match protocol::decode_reply(&line) {
        Some(Ok(_)) => {}
        Some(Err(e)) => return Err(ClientError::Api(e)),
        None => return Err(ClientError::BadReply),
    }
    s.set_read_timeout(None)?;
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 || !on_event(line.trim_end()) {
            return Ok(());
        }
    }
}

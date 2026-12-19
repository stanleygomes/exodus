//! Pedidos de fora para o Exodus já aberto (dono, 2026-12-19): hoje só
//! `exodus diff a b`. O app aberto escuta um socket Unix do usuário em
//! `$XDG_RUNTIME_DIR/exodus/app.sock` (pasta 0700); o comando manda uma
//! linha JSON e espera `ok`. Sem app aberto (ou sem `XDG_RUNTIME_DIR`), o
//! comando abre a janela com o pedido na fila ([`queue`]).

use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use serde_json::{Value, json};

/// Tamanho máximo de um pedido (uma linha).
const MAX_LINE: u64 = 64 * 1024;
/// Espera do comando pela resposta do app.
const TIMEOUT: Duration = Duration::from_secs(3);

/// Um pedido.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// Comparar `old` com `new` (caminhos absolutos): `new` abre no cartão.
    Diff {
        /// O lado antigo.
        old: PathBuf,
        /// O lado novo (o arquivo que abre no editor do cartão).
        new: PathBuf,
    },
}

impl Request {
    /// A linha JSON do pedido.
    #[must_use]
    pub fn encode(&self) -> String {
        match self {
            Self::Diff { old, new } => {
                json!({ "diff": [old.to_string_lossy(), new.to_string_lossy()] }).to_string()
            }
        }
    }

    /// Lê uma linha; `None` se não é um pedido conhecido.
    #[must_use]
    pub fn decode(line: &str) -> Option<Self> {
        let v: Value = serde_json::from_str(line).ok()?;
        let pair = v.get("diff")?.as_array()?;
        let path = |i: usize| -> Option<PathBuf> {
            let p = PathBuf::from(pair.get(i)?.as_str()?);
            p.is_absolute().then_some(p)
        };
        (pair.len() == 2).then_some(())?;
        Some(Self::Diff {
            old: path(0)?,
            new: path(1)?,
        })
    }
}

/// Onde o app escuta; `None` sem `XDG_RUNTIME_DIR`.
#[must_use]
pub fn socket_path() -> Option<PathBuf> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty())?;
    Some(PathBuf::from(dir).join("exodus").join("app.sock"))
}

/// Manda o pedido ao app aberto. Erro = não há app escutando.
pub fn send(req: &Request) -> io::Result<()> {
    let path = socket_path().ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
    let mut s = UnixStream::connect(path)?;
    s.set_read_timeout(Some(TIMEOUT))?;
    s.set_write_timeout(Some(TIMEOUT))?;
    writeln!(s, "{}", req.encode())?;
    let mut reply = String::new();
    BufReader::new(s).read_line(&mut reply)?;
    if reply.trim() == "ok" {
        Ok(())
    } else {
        Err(io::Error::other(reply.trim().to_owned()))
    }
}

/// Começa a escutar. `Ok(None)`: outro Exodus já escuta (este não rouba).
pub fn listen() -> io::Result<Option<UnixListener>> {
    let Some(path) = socket_path() else {
        return Ok(None);
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    if path.exists() {
        if UnixStream::connect(&path).is_ok() {
            return Ok(None);
        }
        std::fs::remove_file(&path)?;
    }
    UnixListener::bind(&path).map(Some)
}

/// Atende os pedidos numa thread própria; cada um vai para `deliver`.
pub fn serve(listener: UnixListener, deliver: impl Fn(Request) + Send + 'static) {
    let spawned = std::thread::Builder::new()
        .name("exodus-ipc".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                if let Err(e) = answer(stream, &deliver) {
                    tracing::debug!(error = %e, "pedido de fora recusado");
                }
            }
        });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "sem thread para os pedidos de fora");
    }
}

fn answer(stream: UnixStream, deliver: &impl Fn(Request)) -> io::Result<()> {
    stream.set_read_timeout(Some(TIMEOUT))?;
    let mut line = String::new();
    BufReader::new((&stream).take(MAX_LINE)).read_line(&mut line)?;
    let mut out = &stream;
    match Request::decode(&line) {
        Some(req) => {
            deliver(req);
            writeln!(out, "ok")
        }
        None => writeln!(out, "unknown request"), // no-i18n: protocolo
    }
}

/// Pedidos que chegaram antes da janela (o próprio `exodus diff` que
/// abriu o app).
static QUEUED: Mutex<Vec<Request>> = Mutex::new(Vec::new());

/// Põe um pedido na fila da abertura.
pub fn queue(req: Request) {
    QUEUED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(req);
}

/// Tira os pedidos da fila da abertura.
#[must_use]
pub fn take_queued() -> Vec<Request> {
    std::mem::take(
        &mut *QUEUED
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ida_e_volta_do_pedido() {
        let r = Request::Diff {
            old: "/a/x.json".into(),
            new: "/b/y.json".into(),
        };
        assert_eq!(Request::decode(&r.encode()), Some(r));
    }

    #[test]
    fn recusa_relativo_e_lixo() {
        assert_eq!(Request::decode(r#"{"diff":["a","/b"]}"#), None);
        assert_eq!(Request::decode(r#"{"diff":["/a"]}"#), None);
        assert_eq!(Request::decode("nada"), None);
    }
}

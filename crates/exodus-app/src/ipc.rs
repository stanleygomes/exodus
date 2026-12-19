//! O lado do app no socket da API (`exodus_cli::protocol`): o primeiro
//! Exodus aberto escuta `$XDG_RUNTIME_DIR/exodus/app.sock` (pasta 0700),
//! cada conexão numa thread, e cada pedido vai para a janela, que
//! responde por um canal. Pedidos de antes da janela (o `exodus diff` que
//! abriu o app) esperam na fila ([`queue`]).

use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use exodus_cli::api::AppCall;
use exodus_cli::client::socket_path;
use exodus_cli::protocol::{self, ApiError, ErrorCode, Request};
use serde_json::Value;

/// Quanto o pedido espera pela janela (um pouco menos que o comando).
const ANSWER_WITHIN: Duration = Duration::from_secs(4);
/// Conexão parada sem pedido fecha depois disto.
const IDLE: Duration = Duration::from_secs(300);

/// O resultado de um pedido.
pub type Outcome = Result<Value, ApiError>;

/// Um pedido para a janela e por onde responder (`None` nos da fila).
pub struct Incoming {
    /// O pedido.
    pub call: AppCall,
    /// Onde a resposta vai.
    pub reply: Option<mpsc::Sender<Outcome>>,
}

impl Incoming {
    /// Responde (quem perguntou pode já ter ido embora).
    pub fn answer(self, outcome: Outcome) {
        if let Some(tx) = self.reply {
            let _ = tx.send(outcome);
        }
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

/// Atende as conexões; cada pedido vai para `deliver`.
pub fn serve(listener: UnixListener, deliver: impl Fn(Incoming) + Send + Sync + 'static) {
    let deliver = Arc::new(deliver);
    let spawned = std::thread::Builder::new()
        .name("exodus-ipc".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let deliver = Arc::clone(&deliver);
                let conn = std::thread::Builder::new()
                    .name("exodus-ipc-conn".into())
                    .spawn(move || {
                        if let Err(e) = converse(&stream, &*deliver) {
                            tracing::debug!(error = %e, "conexão da API caiu");
                        }
                    });
                if let Err(e) = conn {
                    tracing::warn!(error = %e, "sem thread para a conexão da API");
                }
            }
        });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "sem thread para a API");
    }
}

/// Um pedido por linha até a conexão fechar.
fn converse(stream: &UnixStream, deliver: &dyn Fn(Incoming)) -> io::Result<()> {
    stream.set_read_timeout(Some(IDLE))?;
    let mut reader = BufReader::new(stream);
    let mut out = stream;
    loop {
        let mut line = String::new();
        let limit = u64::try_from(protocol::MAX_LINE).unwrap_or(u64::MAX);
        if (&mut reader).take(limit).read_line(&mut line)? == 0 {
            return Ok(());
        }
        if line.trim().is_empty() {
            continue;
        }
        if is_events(&line) {
            return subscribe(stream, &line);
        }
        let (id, outcome) = handle(&line, deliver);
        writeln!(out, "{}", protocol::encode_reply(&id, &outcome))?;
    }
}

/// Pedido de assinar os eventos?
fn is_events(line: &str) -> bool {
    Request::decode(line)
        .ok()
        .and_then(|r| AppCall::from_request(&r).ok())
        .is_some_and(|c| c == AppCall::Events)
}

/// Quem assina os eventos (a conexão fica aberta só para eles).
static SUBSCRIBERS: Mutex<Vec<UnixStream>> = Mutex::new(Vec::new());
/// Quantos são (para a janela não montar evento à toa).
static SUBSCRIBED: AtomicUsize = AtomicUsize::new(0);
/// Assinante que não lê não segura a janela mais que isto.
const EVENT_WRITE: Duration = Duration::from_millis(100);

fn subscribers() -> std::sync::MutexGuard<'static, Vec<UnixStream>> {
    SUBSCRIBERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn subscribe(stream: &UnixStream, line: &str) -> io::Result<()> {
    let id = Request::decode(line).map(|r| r.id).unwrap_or(Value::Null);
    let ok = Ok(serde_json::json!({ "subscribed": true }));
    let mut out = stream;
    writeln!(out, "{}", protocol::encode_reply(&id, &ok))?;
    stream.set_write_timeout(Some(EVENT_WRITE))?;
    let mut subs = subscribers();
    subs.push(stream.try_clone()?);
    SUBSCRIBED.store(subs.len(), Ordering::Relaxed);
    Ok(())
}

/// Há quem escute os eventos?
#[must_use]
pub fn has_subscribers() -> bool {
    SUBSCRIBED.load(Ordering::Relaxed) > 0
}

/// Manda um evento a todos; quem fechou sai da lista.
pub fn emit(event: &Value) {
    let line = format!("{event}\n");
    let mut subs = subscribers();
    subs.retain(|mut s| s.write_all(line.as_bytes()).is_ok());
    SUBSCRIBED.store(subs.len(), Ordering::Relaxed);
}

fn handle(line: &str, deliver: &dyn Fn(Incoming)) -> (Value, Outcome) {
    let req = match Request::decode(line) {
        Ok(req) => req,
        Err((id, e)) => return (id, Err(e)),
    };
    let call = match AppCall::from_request(&req) {
        Ok(call) => call,
        Err(e) => return (req.id, Err(e)),
    };
    let (tx, rx) = mpsc::channel();
    deliver(Incoming {
        call,
        reply: Some(tx),
    });
    // no-i18n: protocolo
    let late = "the window did not answer";
    let outcome = rx
        .recv_timeout(ANSWER_WITHIN)
        .unwrap_or_else(|_| Err(ApiError::new(ErrorCode::Timeout, late)));
    (req.id, outcome)
}

/// Pedidos que chegaram antes da janela.
static QUEUED: Mutex<Vec<AppCall>> = Mutex::new(Vec::new());

/// Põe um pedido na fila da abertura.
pub fn queue(call: AppCall) {
    QUEUED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(call);
}

/// Tira os pedidos da fila da abertura.
#[must_use]
pub fn take_queued() -> Vec<AppCall> {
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
    fn responde_com_o_id_e_valida_antes_da_janela() {
        let ok = |inc: Incoming| inc.answer(Ok(Value::Bool(true)));
        let (id, out) = handle(r#"{"id":9,"method":"status"}"#, &ok);
        assert_eq!((id, out), (Value::from(9), Ok(Value::Bool(true))));
        let never = |_: Incoming| panic!("não devia chegar na janela");
        let (_, out) = handle(r#"{"method":"nada"}"#, &never);
        assert_eq!(out.unwrap_err().code, ErrorCode::UnknownMethod);
        let (_, out) = handle("lixo", &never);
        assert_eq!(out.unwrap_err().code, ErrorCode::Parse);
    }
}

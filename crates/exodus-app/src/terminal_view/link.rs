//! Tarefas de rede da vista: conectar e receber o data stream, com recuo
//! entre reaberturas. O control (eventos, reconexão, dono do bloco) fica
//! em `control.rs`. Tudo no executor do GPUI (os canais do proto não
//! dependem de runtime).

use std::time::{Duration, Instant};

use exodus_proto::{DataEvent, StreamEnd};
use gpui::{AsyncApp, Context, WeakEntity};

use super::retry::Next;
use super::{Link, Status, TerminalView};
use crate::connection::{self, is_gone, open_stream};

/// Máximo de eventos por lote (um `update` + um redesenho por lote).
const BATCH_EVENTS: usize = 512;
/// Máximo de bytes por lote: a UI respira entre lotes.
const BATCH_BYTES: usize = 2 * 1024 * 1024;

/// Por que o stream parou.
struct Failure {
    /// Quanto tempo o stream durou (zero = nem abriu).
    lived: Duration,
    /// Texto para o cabeçalho, se desistirmos.
    why: String,
    /// O terminal sumiu do server: não adianta tentar de novo.
    gone: bool,
}

impl TerminalView {
    /// Conecta e começa a receber.
    pub(super) fn start(&mut self, cx: &mut Context<Self>) {
        let endpoint = self.endpoint.clone();
        let pick = self.pick.clone();
        self.connect_task = Some(cx.spawn(async move |this, cx| {
            match connect(endpoint, &pick, None).await {
                Ok(link) => {
                    tracing::info!(session = %link.target.session, block = %link.target.block, "conectado");
                    let _ = this.update(cx, |v, cx| v.attach_link(link, cx));
                }
                Err(e) => {
                    tracing::error!(error = %e, "não conectou ao Rex");
                    let msg = t!(
                        "card.no_connection",
                        reason = crate::fleet::link::human_error(&e)
                    );
                    let _ = this.update(cx, |v, cx| v.set_status(Status::Closed(msg), cx));
                }
            }
        }));
    }

    /// Passa a usar `link`: escuta o control, abre o stream, manda as
    /// teclas guardadas e relê o estado (vira dono se tiver foco).
    pub(super) fn attach_link(&mut self, link: Link, cx: &mut Context<Self>) {
        self.title = link.target.label.clone().into();
        self.link = Some(link.clone());
        self.resize.reset();
        self.backoff.reset();
        if self.shared.is_none() {
            self.listen_control(link, cx);
        }
        self.reopen_stream(Duration::ZERO, cx);
        self.flush_pending_keys(cx);
        self.resync(cx);
    }

    /// (Re)abre o data stream depois de `delay`; o stream anterior para
    /// (a tarefa dele é descartada e a geração muda).
    pub(super) fn reopen_stream(&mut self, delay: Duration, cx: &mut Context<Self>) {
        let Some(link) = self.link.clone() else {
            return;
        };
        self.generation += 1;
        let generation = self.generation;
        self.stream_task = Some(cx.spawn(async move |this, cx| {
            if !delay.is_zero() {
                cx.background_executor().timer(delay).await;
            }
            stream_loop(this, link, generation, cx).await;
        }));
    }

    pub(super) const fn stream_is_current(&self, generation: u64) -> bool {
        self.generation == generation
    }

    /// O stream da geração `generation` parou: tenta de novo com recuo, ou
    /// desiste (terminal sumiu ou falhas seguidas demais).
    fn stream_failed(&mut self, generation: u64, f: Failure, cx: &mut Context<Self>) {
        if !self.stream_is_current(generation) {
            return;
        }
        if f.gone {
            return self.set_status(Status::Closed(f.why), cx);
        }
        match self.backoff.failed(f.lived) {
            Next::Wait(delay) => {
                self.set_status(Status::Reconnecting, cx);
                self.reopen_stream(delay, cx);
            }
            Next::GiveUp => {
                let n = self.backoff.failures();
                tracing::error!(why = %f.why, n, "stream desistiu");
                let msg = tp!("terminal.failures", n, reason = f.why);
                self.set_status(Status::Closed(msg), cx);
            }
        }
    }

    fn stream_ended(
        &mut self,
        generation: u64,
        end: Option<StreamEnd>,
        lived: Duration,
        cx: &mut Context<Self>,
    ) {
        tracing::info!(?end, "data stream terminou");
        if !self.stream_is_current(generation) {
            return;
        }
        match end_action(end.as_ref(), matches!(self.status, Status::Exited(_))) {
            EndAction::Close(why) => self.set_status(Status::Closed(why), cx),
            EndAction::Ignore => {}
            EndAction::Reopen(why) => {
                let gone = false;
                self.stream_failed(generation, Failure { lived, why, gone }, cx);
            }
        }
    }
}

/// O que fazer quando o stream termina.
#[derive(Debug, PartialEq, Eq)]
enum EndAction {
    /// Parar e mostrar o motivo.
    Close(String),
    /// Nada (o programa já saiu e o server fechou o stream).
    Ignore,
    /// Ticket novo (`data.connect`) e reabrir, dentro do recuo.
    Reopen(String),
}

/// `ReconnectRequired` e `Failed` (inclusive o RESUME recusado do rex
/// 1.0.1 depois de uma queda silenciosa, que não adianta repetir) reabrem
/// com ticket novo: vem snapshot novo, a tela não perde nada.
fn end_action(end: Option<&StreamEnd>, exited: bool) -> EndAction {
    match end {
        Some(StreamEnd::BlockClosed) => EndAction::Close(t!("terminal.closed").into()),
        Some(StreamEnd::Closed) if exited => EndAction::Ignore,
        _ => EndAction::Reopen(t!("terminal.stream_ended", reason = format!("{end:?}"))),
    }
}

pub(super) async fn connect(
    endpoint: exodus_proto::Endpoint,
    pick: &connection::Pick,
    token: Option<String>,
) -> anyhow::Result<Link> {
    let control = connection::connect(endpoint, token).await?;
    let target = connection::open(&control, pick).await?;
    Ok(Link { control, target })
}

async fn stream_loop(
    this: WeakEntity<TerminalView>,
    link: Link,
    generation: u64,
    cx: &mut AsyncApp,
) {
    let stream = match open_stream(&link.control, &link.target).await {
        Ok(stream) => stream,
        Err(e) => {
            let f = open_failure(&e);
            let _ = this.update(cx, |v, cx| v.stream_failed(generation, f, cx));
            return;
        }
    };
    let opened = Instant::now();
    let rx = stream.events();
    while let Ok(first) = rx.recv().await {
        let batch = collect_batch(first, &rx);
        let alive = this.update(cx, |v, cx| {
            v.stream_is_current(generation)
                .then(|| v.apply_batch(batch, cx))
        });
        match alive {
            Ok(Some(true)) => yield_now().await,
            Ok(Some(false)) => {
                let f = Failure {
                    lived: opened.elapsed(),
                    why: t!("terminal.stream_unreadable").into(),
                    gone: false,
                };
                let _ = this.update(cx, |v, cx| v.stream_failed(generation, f, cx));
                return;
            }
            _ => return,
        }
    }
    let end = stream.end_reason();
    let lived = opened.elapsed();
    let _ = this.update(cx, |v, cx| v.stream_ended(generation, end, lived, cx));
}

fn open_failure(e: &anyhow::Error) -> Failure {
    tracing::warn!(error = %e, "stream não abriu");
    Failure {
        lived: Duration::ZERO,
        why: t!(
            "terminal.stream_failed",
            reason = crate::fleet::link::human_error(e)
        ),
        gone: is_gone(e),
    }
}

fn collect_batch(first: DataEvent, rx: &async_channel::Receiver<DataEvent>) -> Vec<DataEvent> {
    let mut bytes = event_len(&first);
    let mut batch = vec![first];
    while batch.len() < BATCH_EVENTS && bytes < BATCH_BYTES {
        let Ok(next) = rx.try_recv() else { break };
        bytes += event_len(&next);
        batch.push(next);
    }
    batch
}

fn event_len(e: &DataEvent) -> usize {
    match e {
        DataEvent::Output(b) => b.len(),
        DataEvent::Snapshot(b) => b.len(),
        _ => 0,
    }
}

/// Devolve a vez ao executor uma vez (deixa a UI desenhar entre lotes).
async fn yield_now() {
    let mut yielded = false;
    std::future::poll_fn(|ctx| {
        if yielded {
            std::task::Poll::Ready(())
        } else {
            yielded = true;
            ctx.waker().wake_by_ref();
            std::task::Poll::Pending
        }
    })
    .await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fim_do_stream_decide_reabrir_ou_fechar() {
        let resume = StreamEnd::Failed("resume failed: Unavailable".into());
        assert!(matches!(
            end_action(Some(&resume), false),
            EndAction::Reopen(_)
        ));
        let again = StreamEnd::ReconnectRequired;
        assert!(matches!(
            end_action(Some(&again), false),
            EndAction::Reopen(_)
        ));
        assert!(matches!(end_action(None, false), EndAction::Reopen(_)));
        assert!(matches!(
            end_action(Some(&StreamEnd::BlockClosed), false),
            EndAction::Close(_)
        ));
        assert_eq!(
            end_action(Some(&StreamEnd::Closed), true),
            EndAction::Ignore
        );
        assert!(matches!(
            end_action(Some(&StreamEnd::Closed), false),
            EndAction::Reopen(_)
        ));
    }
}

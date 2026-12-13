//! Tarefas de rede da vista: conectar, receber o stream, eventos do
//! control e reconexão. Tudo no executor do GPUI (os canais do proto não
//! dependem de runtime).

use std::time::Duration;

use exodus_proto::{
    BlockEvent, ControlEvent, DataEvent, DataStream, Event, OwnMode, SessionEvent, StreamEnd,
};
use gpui::{AsyncApp, Context, WeakEntity};

use super::{Link, Status, TerminalView};
use crate::connection::{self, open_stream};

/// Máximo de eventos por lote (um `update` + um redesenho por lote).
const BATCH_EVENTS: usize = 512;
/// Máximo de bytes por lote: a UI respira entre lotes.
const BATCH_BYTES: usize = 2 * 1024 * 1024;
/// Espera entre tentativas de reconexão.
const RETRY: [u64; 5] = [100, 250, 500, 1000, 2000];

impl TerminalView {
    /// Conecta e começa a receber.
    pub(super) fn start(&mut self, cx: &mut Context<Self>) {
        let endpoint = self.endpoint.clone();
        let pick = self.pick.clone();
        let task = cx.spawn(async move |this, cx| {
            let link = match connect(endpoint, &pick, None).await {
                Ok(link) => link,
                Err(e) => {
                    tracing::error!(error = %e, "não conectou ao Rex");
                    let msg = format!("sem conexão: {e:#}");
                    let _ = this.update(cx, |v, cx| v.set_status(Status::Closed(msg), cx));
                    return;
                }
            };
            tracing::info!(session = %link.target.session, block = %link.target.block, "conectado");
            let _ = this.update(cx, |v, cx| v.attach_link(link, cx));
        });
        self.tasks.push(task);
    }

    /// Passa a usar `link`: escuta o control, abre o stream, vira dono.
    fn attach_link(&mut self, link: Link, cx: &mut Context<Self>) {
        self.title = link.target.label.clone().into();
        self.link = Some(link.clone());
        self.requested = None;
        self.tasks.clear();
        self.tasks.push(cx.spawn({
            let link = link.clone();
            async move |this, cx| control_loop(this, link, cx).await
        }));
        self.reopen_stream(cx);
        self.take_ownership(cx);
    }

    /// (Re)abre o data stream; o stream anterior para sozinho.
    pub(super) fn reopen_stream(&mut self, cx: &mut Context<Self>) {
        let Some(link) = self.link.clone() else {
            return;
        };
        self.generation += 1;
        let generation = self.generation;
        self.tasks.push(cx.spawn(async move |this, cx| {
            stream_loop(this, link, generation, cx).await;
        }));
    }

    /// Vira dono do bloco (o tamanho passa a seguir esta janela) e pede o
    /// tamanho da janela.
    pub(super) fn take_ownership(&mut self, cx: &mut Context<Self>) {
        let Some(link) = self.link.clone() else {
            return;
        };
        let fut = link.control.own_block(
            &link.target.session,
            std::slice::from_ref(&link.target.block),
            OwnMode::Take,
        );
        self.requested = None;
        cx.spawn(async move |this, cx| {
            match fut.await {
                Ok(_) => tracing::debug!("dono do bloco"),
                Err(e) => tracing::warn!(error = %e, "own_block falhou"),
            }
            let _ = this.update(cx, |v, cx| v.request_resize(cx));
        })
        .detach();
    }

    fn stream_is_current(&self, generation: u64) -> bool {
        self.generation == generation
    }
}

async fn connect(
    endpoint: exodus_proto::Endpoint,
    pick: &connection::Pick,
    token: Option<String>,
) -> anyhow::Result<Link> {
    let control = connection::connect(endpoint, token).await?;
    let target = connection::open(&control, pick).await?;
    Ok(Link { control, target })
}

/// Abre o stream com novas tentativas; `None` se a vista sumiu ou ficou velha.
async fn open_with_retry(
    this: &WeakEntity<TerminalView>,
    link: &Link,
    generation: u64,
    cx: &mut AsyncApp,
) -> Option<DataStream> {
    let mut attempt = 0;
    loop {
        match open_stream(&link.control, &link.target).await {
            Ok(stream) => return Some(stream),
            Err(e) => tracing::warn!(error = %e, attempt, "stream não abriu"),
        }
        let current = this.update(cx, |v, cx| {
            v.set_status(Status::Reconnecting, cx);
            v.stream_is_current(generation)
        });
        if !current.unwrap_or(false) {
            return None;
        }
        let wait = RETRY[attempt.min(RETRY.len() - 1)];
        cx.background_executor()
            .timer(Duration::from_millis(wait))
            .await;
        attempt += 1;
    }
}

async fn stream_loop(
    this: WeakEntity<TerminalView>,
    link: Link,
    generation: u64,
    cx: &mut AsyncApp,
) {
    let Some(stream) = open_with_retry(&this, &link, generation, cx).await else {
        return;
    };
    let rx = stream.events();
    while let Ok(first) = rx.recv().await {
        let batch = collect_batch(first, &rx);
        let alive = this.update(cx, |v, cx| {
            if !v.stream_is_current(generation) {
                return None;
            }
            Some(v.apply_batch(batch, cx))
        });
        match alive {
            Ok(Some(true)) => yield_now().await,
            Ok(Some(false)) => {
                let _ = this.update(cx, |v, cx| v.reopen_stream(cx));
                return;
            }
            _ => return,
        }
    }
    let end = stream.end_reason();
    tracing::info!(?end, "data stream terminou");
    let _ = this.update(cx, |v, cx| {
        if !v.stream_is_current(generation) {
            return;
        }
        match end {
            Some(StreamEnd::BlockClosed) => {
                v.set_status(Status::Closed("terminal fechado".into()), cx)
            }
            Some(StreamEnd::Closed) if matches!(v.status, Status::Exited(_)) => {}
            _ => {
                v.set_status(Status::Reconnecting, cx);
                v.reopen_stream(cx);
            }
        }
    });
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

async fn control_loop(this: WeakEntity<TerminalView>, link: Link, cx: &mut AsyncApp) {
    let rx = link.control.events();
    loop {
        let event = rx.recv().await.unwrap_or(ControlEvent::Closed(None));
        let keep = this.update(cx, |v, cx| v.on_control_event(&link, event, cx));
        if !matches!(keep, Ok(true)) {
            return;
        }
    }
}

impl TerminalView {
    /// Trata um evento do control; `false` = parar de escutar.
    fn on_control_event(
        &mut self,
        link: &Link,
        event: ControlEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        match event {
            ControlEvent::Event(msg) => {
                if let Event::Session {
                    event:
                        SessionEvent::Block {
                            block_id, event, ..
                        },
                    ..
                } = msg.event
                    && block_id == link.target.block
                {
                    self.on_block_event(event, cx);
                }
                true
            }
            ControlEvent::Gap(_) | ControlEvent::Overflow { .. } => {
                // Eventos perdidos: o que importa aqui (título, dono) é
                // pedido de novo.
                self.take_ownership(cx);
                true
            }
            ControlEvent::Closed(reason) => {
                tracing::warn!(?reason, "control caiu");
                self.reconnect_control(link.clone(), cx);
                false
            }
        }
    }

    fn on_block_event(&mut self, event: BlockEvent, cx: &mut Context<Self>) {
        match event {
            BlockEvent::TitleChanged(t) => {
                self.title = t.title.into();
                cx.notify();
            }
            BlockEvent::ChildExited(e) => self.set_status(Status::Exited(e.exit_code), cx),
            _ => {}
        }
    }

    /// Reconecta o control com o token, reanexa e reabre o stream.
    fn reconnect_control(&mut self, old: Link, cx: &mut Context<Self>) {
        self.set_status(Status::Reconnecting, cx);
        self.generation += 1;
        let endpoint = self.endpoint.clone();
        let pick = connection::Pick {
            session: Some(old.target.session.to_string()),
            shell_options: None,
        };
        let token = old.control.reconnect_token().map(str::to_owned);
        self.tasks.push(cx.spawn(async move |this, cx| {
            let mut attempt = 0;
            loop {
                match connect(endpoint.clone(), &pick, token.clone()).await {
                    Ok(link) => {
                        let _ = this.update(cx, |v, cx| v.attach_link(link, cx));
                        return;
                    }
                    Err(e) => tracing::warn!(error = %e, attempt, "reconexão falhou"),
                }
                if this.upgrade().is_none() {
                    return;
                }
                let wait = RETRY[attempt.min(RETRY.len() - 1)];
                cx.background_executor()
                    .timer(Duration::from_millis(wait))
                    .await;
                attempt += 1;
            }
        }));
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

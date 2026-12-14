//! O control da vista: eventos do server, reconexão com o token, dono do
//! bloco (só com a janela ativa e o terminal em foco) e releitura do
//! estado depois de eventos perdidos.

use exodus_proto::{
    BlockEvent, BlockId, BlockInfo, ClientId, ControlEvent, Event, KeyInput, OwnMode, SessionEvent,
    SessionView,
};
use gpui::{AppContext, AsyncApp, Context, WeakEntity};

use super::link::connect;
use super::{Link, Status, TerminalView, retry};
use crate::connection::{self, is_gone};

impl TerminalView {
    /// Escuta os eventos do control de `link` (a escuta anterior para).
    pub(super) fn listen_control(&mut self, link: Link, cx: &mut Context<Self>) {
        self.control_task = Some(cx.spawn(async move |this, cx| {
            control_loop(this, link, cx).await;
        }));
    }

    /// Relê título, estado e dono do bloco; vira dono se tiver foco.
    pub(super) fn resync(&mut self, cx: &mut Context<Self>) {
        self.refresh_state(cx);
        self.take_ownership(cx);
    }

    /// Painel na tela (`true`) ou fora dela: na tela, vira dono do
    /// tamanho com a janela ativa, como o focado (vários lado a lado).
    pub fn set_shown(&mut self, shown: bool, cx: &mut Context<Self>) {
        if self.shown == shown {
            return;
        }
        self.shown = shown;
        self.take_ownership(cx);
    }

    /// Vira dono do bloco (o tamanho passa a seguir esta janela), só se a
    /// janela estiver ativa e o terminal com foco ou na tela: não rouba
    /// de quem usa.
    pub(super) fn take_ownership(&mut self, cx: &mut Context<Self>) {
        if !(self.active && (self.focused || self.shown)) {
            return;
        }
        let Some(link) = self.link.clone() else {
            return;
        };
        let block = link.target.block.clone();
        let me = link.control.client_id().cloned();
        let fut = link.control.own_block(
            &link.target.session,
            std::slice::from_ref(&block),
            OwnMode::Take,
        );
        cx.spawn(async move |this, cx| {
            let owner = match fut.await {
                Ok(blocks) => blocks
                    .iter()
                    .find(|b| b.block_id.as_ref() == Some(&block))
                    .is_none_or(|b| me.is_none() || b.owner == me),
                Err(e) => {
                    tracing::warn!(error = %e, "own_block falhou");
                    false
                }
            };
            tracing::debug!(owner, "own_block");
            let _ = this.update(cx, |v, cx| v.set_owner(owner, cx));
        })
        .detach();
    }

    fn set_owner(&mut self, owner: bool, cx: &mut Context<Self>) {
        self.resize.set_owner(owner);
        if owner {
            self.request_resize(cx);
        }
    }

    /// `session.view` + título + processo: o que eventos perdidos mudariam.
    fn refresh_state(&mut self, cx: &mut Context<Self>) {
        let Some(link) = self.link.clone() else {
            return;
        };
        let (session, block) = (&link.target.session, &link.target.block);
        let view = link.control.view(session);
        let title = link.control.title(session, block);
        let process = link.control.process(session, block);
        cx.spawn(async move |this, cx| {
            let view = view.await;
            let (title, process) = (title.await, process.await);
            let _ = this.update(cx, |v, cx| {
                if !v.link_is(&link) {
                    return;
                }
                match view.map_err(anyhow::Error::from) {
                    Ok(view) => v.apply_view(&link, &view, cx),
                    Err(e) if is_gone(&e) => {
                        v.set_status(Status::Closed(t!("terminal.session_closed").into()), cx);
                    }
                    Err(e) => tracing::warn!(error = %e, "session.view falhou"),
                }
                if let Ok(t) = title
                    && !t.title.is_empty()
                {
                    v.title = t.title.into();
                }
                if let Ok(Some(exit)) = process.map(|p| p.last_exit) {
                    v.set_status(Status::Exited(exit.exit_code), cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn apply_view(&mut self, link: &Link, view: &SessionView, cx: &mut Context<Self>) {
        match find_block(view, &link.target.block) {
            None => self.set_status(Status::Closed(t!("terminal.closed").into()), cx),
            Some(info) => {
                let owner = is_me(info.owner.as_ref(), link.control.client_id());
                self.set_owner(owner, cx);
            }
        }
    }

    fn link_is(&self, link: &Link) -> bool {
        self.link.as_ref().is_some_and(|l| l.target == link.target)
    }

    /// Trata um evento do control; `false` = parar de escutar.
    pub(super) fn on_control_event(
        &mut self,
        link: &Link,
        event: ControlEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        match event {
            ControlEvent::Event(msg) => {
                if let Event::Session { event, .. } = msg.event {
                    self.on_session_event(link, event, cx);
                }
                true
            }
            ControlEvent::Gap(_) | ControlEvent::Overflow { .. } => {
                // Eventos perdidos: título, estado e dono são relidos.
                self.resync(cx);
                true
            }
            ControlEvent::Closed(reason) => {
                log_control_closed(reason.as_ref());
                if self.shared.is_some() {
                    self.hub_lost(cx);
                } else {
                    self.reconnect_control(link, cx);
                }
                false
            }
        }
    }

    fn on_session_event(&mut self, link: &Link, event: SessionEvent, cx: &mut Context<Self>) {
        let mine = |b: &BlockId| *b == link.target.block;
        match event {
            SessionEvent::Block {
                block_id, event, ..
            } if mine(&block_id) => self.on_block_event(event, cx),
            SessionEvent::BlockOwnerChanged {
                block_id, owner, ..
            } if mine(&block_id) => {
                self.set_owner(is_me(owner.as_ref(), link.control.client_id()), cx);
            }
            SessionEvent::BlockClosed { block_id } if mine(&block_id) => {
                self.set_status(Status::Closed(t!("terminal.closed").into()), cx);
            }
            _ => {}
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

    /// Reconecta o control com o token, reanexa e reabre o stream. Teclas
    /// digitadas enquanto isso ficam na fila. Sessão sumida = fechado.
    fn reconnect_control(&mut self, old: &Link, cx: &mut Context<Self>) {
        self.set_status(Status::Reconnecting, cx);
        self.link = None;
        self.generation += 1;
        self.stream_task = None;
        let endpoint = self.endpoint.clone();
        let pick = connection::Pick {
            session: Some(old.target.session.to_string()),
            shell_options: None,
        };
        let token = old.control.reconnect_token().map(str::to_owned);
        self.connect_task = Some(cx.spawn(async move |this, cx| {
            reconnect_loop(this, endpoint, pick, token, cx).await;
        }));
    }

    fn session_gone(&mut self, e: &anyhow::Error, cx: &mut Context<Self>) {
        tracing::error!(error = %e, "sessão sumiu: sem reconexão");
        self.set_status(Status::Closed(crate::fleet::link::human_error(e)), cx);
    }

    /// Manda `key` agora, ou guarda se o control está voltando.
    pub(super) fn dispatch_key(&mut self, key: &KeyInput, cx: &mut Context<Self>) {
        if let Some(link) = &self.link {
            send_key(link, key, cx);
        } else if matches!(self.status, Status::Connecting | Status::Reconnecting)
            && !self.pending_keys.push(key.clone())
        {
            tracing::warn!("fila de teclas cheia: tecla descartada");
        }
    }

    pub(super) fn flush_pending_keys(&mut self, cx: &mut Context<Self>) {
        let Some(link) = self.link.clone() else {
            return;
        };
        let keys: Vec<KeyInput> = self.pending_keys.drain().collect();
        if !keys.is_empty() {
            tracing::debug!(n = keys.len(), "reenviando teclas guardadas");
        }
        for key in &keys {
            send_key(&link, key, cx);
        }
    }
}

/// `client.key` (os pedidos vão na ordem das chamadas).
fn send_key(link: &Link, key: &KeyInput, cx: &mut Context<TerminalView>) {
    let fut = link
        .control
        .key(&link.target.session, Some(&link.target.block), key);
    cx.background_spawn(async move {
        if let Err(e) = fut.await {
            tracing::warn!(error = %e, "client.key falhou");
        }
    })
    .detach();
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

async fn reconnect_loop(
    this: WeakEntity<TerminalView>,
    endpoint: exodus_proto::Endpoint,
    pick: connection::Pick,
    token: Option<String>,
    cx: &mut AsyncApp,
) {
    let mut attempt = 0;
    loop {
        let result = connect(endpoint.clone(), &pick, token.clone()).await;
        if reconnected(&this, result, attempt, cx) || this.upgrade().is_none() {
            return;
        }
        cx.background_executor().timer(retry::delay(attempt)).await;
        attempt += 1;
    }
}

/// Trata uma tentativa de reconexão; `true` = acabou (deu certo ou a
/// sessão sumiu).
fn reconnected(
    this: &WeakEntity<TerminalView>,
    result: anyhow::Result<Link>,
    attempt: u32,
    cx: &mut AsyncApp,
) -> bool {
    match result {
        Ok(link) => {
            let _ = this.update(cx, |v, cx| v.attach_link(link, cx));
            true
        }
        Err(e) if is_gone(&e) => {
            let _ = this.update(cx, |v, cx| v.session_gone(&e, cx));
            true
        }
        Err(e) => {
            log_retry(&e, attempt);
            false
        }
    }
}

fn log_retry(e: &anyhow::Error, attempt: u32) {
    tracing::warn!(error = %e, attempt, "reconexão falhou");
}

fn log_control_closed(reason: Option<&(u16, String)>) {
    tracing::warn!(?reason, "control caiu");
}

/// O bloco na view (em qualquer aba e camada).
#[must_use]
pub fn find_block<'a>(view: &'a SessionView, block: &BlockId) -> Option<&'a BlockInfo> {
    view.windows
        .iter()
        .flat_map(|w| w.layers.iter())
        .flat_map(|l| l.blocks.iter())
        .find(|b| b.block_id.as_ref() == Some(block))
}

/// `owner` é este client?
fn is_me(owner: Option<&ClientId>, me: Option<&ClientId>) -> bool {
    owner.is_some() && owner == me
}

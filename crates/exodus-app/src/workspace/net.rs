//! A rede do modelo, sem GPUI: cada [`Effect`] vira pedidos ao control e
//! a resposta ([`Outcome`]) volta ao modelo por
//! [`Workspace::apply_outcome`]. As ações da lateral (fechar com desfazer,
//! reabrir, mover) também moram aqui. O app roda isso no executor do GPUI;
//! os testes, com `block_on`.

use std::future::Future;

use exodus_proto::control::terminal::{ProcessState, Pwd, Title};
use exodus_proto::event::block::ProgramStatusRecord;
use exodus_proto::{BlockId, Control, Result, SessionId, SessionView, WindowId};
use serde_json::{Value, json};

use super::icons::dir_items;
use super::{Effect, Workspace};

/// Resposta de um [`Effect`].
#[derive(Debug)]
pub enum Outcome {
    /// `session.attach`/`session.view`.
    View {
        /// Host.
        host: String,
        /// Sessão pedida.
        session: SessionId,
        /// A view (erro = a sessão sumiu ou o control caiu).
        view: Result<SessionView>,
    },
    /// Dados do bloco de uma aba.
    Info(Box<BlockInfo>),
    /// `terminal.list_dir`.
    Listing {
        /// Host.
        host: String,
        /// Pasta.
        path: String,
        /// Itens (`None` se falhou: não vai ao cache).
        items: Option<Vec<exodus_core::detect::DirItem>>,
    },
}

/// Dados do bloco de uma aba (resposta de [`Effect::FetchInfo`]).
#[derive(Debug)]
pub struct BlockInfo {
    /// Host.
    pub host: String,
    /// Sessão.
    pub session: SessionId,
    /// Bloco.
    pub block: BlockId,
    /// `terminal.process`.
    pub process: Result<ProcessState>,
    /// `terminal.pwd`.
    pub pwd: Result<Pwd>,
    /// `terminal.title`.
    pub title: Result<Title>,
    /// `terminal.program_status`.
    pub status: Result<Vec<ProgramStatusRecord>>,
}

/// Faz os pedidos de `effect` (os futures saem prontos: podem rodar em
/// qualquer executor).
pub fn request(control: &Control, effect: Effect) -> impl Future<Output = Outcome> + Send + use<> {
    let control = control.clone();
    async move {
        match effect {
            Effect::Attach { host, session } => {
                let view = control.attach(&session).await.map(|a| a.view);
                Outcome::View {
                    host,
                    session,
                    view,
                }
            }
            Effect::FetchView { host, session } => {
                let view = control.view(&session).await;
                Outcome::View {
                    host,
                    session,
                    view,
                }
            }
            Effect::FetchInfo {
                host,
                session,
                block,
            } => info(&control, host, session, block).await,
            Effect::ListDir {
                host,
                session,
                block,
                path,
            } => {
                let listing = control.list_dir(&session, &block, &path, true).await;
                let items = listing.ok().and_then(|l| dir_items(&l));
                Outcome::Listing { host, path, items }
            }
        }
    }
}

async fn info(control: &Control, host: String, session: SessionId, block: BlockId) -> Outcome {
    let process = control.process(&session, &block);
    let pwd = control.pwd(&session, &block);
    let title = control.title(&session, &block);
    let status = control.program_status(&session, &block);
    Outcome::Info(Box::new(BlockInfo {
        process: process.await,
        pwd: pwd.await,
        title: title.await,
        status: status.await,
        host,
        session,
        block,
    }))
}

impl Workspace {
    /// Aplica a resposta de um pedido; devolve os próximos pedidos.
    pub fn apply_outcome(&mut self, outcome: Outcome) -> Vec<Effect> {
        match outcome {
            Outcome::View { host, view, .. } => match view {
                Ok(view) => self.apply_view(&host, &view),
                Err(e) => {
                    tracing::debug!(error = %e, "view falhou (sessão sumiu?)");
                    Vec::new()
                }
            },
            Outcome::Info(info) => self.apply_info(&info),
            Outcome::Listing { host, path, items } => self.apply_listing(&host, &path, items),
        }
    }
}

impl Workspace {
    fn apply_info(&mut self, info: &BlockInfo) -> Vec<Effect> {
        let Some(key) = self.tab_of_block(&info.host, &info.session, &info.block) else {
            return self.pane_info(info);
        };
        let mut fx = Vec::new();
        if let Ok(p) = &info.process {
            fx.extend(self.apply_process(&key, p));
        }
        if let Ok(p) = &info.pwd {
            fx.extend(self.apply_pwd(&key, p.pwd.as_deref()));
        }
        if let Ok(t) = &info.title {
            self.apply_title(&key, &t.title);
        }
        if let Ok(s) = &info.status {
            fx.extend(self.apply_status(&key, s));
        }
        fx
    }
}

/// `session.close_window` que dá para desfazer (`client.undo_close`).
pub fn close_window(
    control: &Control,
    session: &SessionId,
    window: &WindowId,
) -> impl Future<Output = Result<()>> + Send + use<> {
    let payload = json!({ "session_id": session, "window_id": window, "undoable": true });
    let fut = control.request("session.close_window", payload);
    async move { fut.await.map(|_| ()) }
}

/// `session.focus_block`: o painel `block` passa a ser o focado da
/// janela (e ela a ativa). Vale para todos os clients; a view nova chega
/// como `session_view_changed`.
pub fn focus_block(
    control: &Control,
    session: &SessionId,
    block: &BlockId,
) -> impl Future<Output = Result<()>> + Send + use<> {
    let payload = json!({ "session_id": session, "block_id": block });
    let fut = control.request("session.focus_block", payload);
    async move { fut.await.map(|_| ()) }
}

/// `session.new_split`: um painel novo (shell) à direita (`vertical` =
/// embaixo) do painel `anchor`, já focado, na pasta `cwd` (se houver).
/// A view nova chega como `session_view_changed`.
pub fn new_split(
    control: &Control,
    session: &SessionId,
    anchor: &BlockId,
    vertical: bool,
    cwd: Option<&str>,
) -> impl Future<Output = Result<()>> + Send + use<> {
    let layout = exodus_proto::shell_layout(cwd.map(|d| json!({ "cwd": d })));
    let payload = json!({
        "session_id": session,
        "anchor_id": anchor,
        "direction": if vertical { "vertical" } else { "horizontal" },
        "side": "after",
        "focus": true,
        "layout": control.dress(layout),
    });
    let fut = control.request("session.new_split", payload);
    async move { fut.await.map(|_| ()) }
}

/// `session.resize_pane`: move a divisória `border`.
pub fn resize_pane(
    control: &Control,
    session: &SessionId,
    border: &super::layout::Border,
) -> impl Future<Output = Result<()>> + Send + use<> {
    let payload = json!({
        "session_id": session,
        "direction": if border.vertical { "vertical" } else { "horizontal" },
        "before_block_id": border.before,
        "after_block_id": border.after,
        "ratio": border.ratio,
    });
    let fut = control.request("session.resize_pane", payload);
    async move { fut.await.map(|_| ()) }
}

/// `session.zoom_block`: maximiza o painel `block` ou volta ao layout.
pub fn zoom_block(
    control: &Control,
    session: &SessionId,
    block: &BlockId,
) -> impl Future<Output = Result<()>> + Send + use<> {
    let payload = json!({ "session_id": session, "block_id": block });
    let fut = control.request("session.zoom_block", payload);
    async move { fut.await.map(|_| ()) }
}

/// `session.move_block`: põe o painel `block` ao lado de `anchor`
/// (`vertical` = em cima/embaixo; `before` = esquerda/cima).
pub fn move_block(
    control: &Control,
    session: &SessionId,
    block: &BlockId,
    anchor: &BlockId,
    vertical: bool,
    before: bool,
) -> impl Future<Output = Result<()>> + Send + use<> {
    let payload = json!({
        "session_id": session,
        "block_id": block,
        "anchor_block_id": anchor,
        "direction": if vertical { "vertical" } else { "horizontal" },
        "side": if before { "before" } else { "after" },
    });
    let fut = control.request("session.move_block", payload);
    async move { fut.await.map(|_| ()) }
}

/// `session.swap_blocks`: troca os painéis `a` e `b` de lugar.
pub fn swap_blocks(
    control: &Control,
    session: &SessionId,
    a: &BlockId,
    b: &BlockId,
) -> impl Future<Output = Result<()>> + Send + use<> {
    let payload = json!({ "session_id": session, "block_id": a, "other_block_id": b });
    let fut = control.request("session.swap_blocks", payload);
    async move { fut.await.map(|_| ()) }
}

/// `block.close` que dá para desfazer: fecha o painel `block` (o último
/// da janela fecha a janela junto).
pub fn close_block(
    control: &Control,
    session: &SessionId,
    block: &BlockId,
) -> impl Future<Output = Result<()>> + Send + use<> {
    let payload = json!({ "session_id": session, "block_id": block, "undoable": true });
    let fut = control.request("block.close", payload);
    async move { fut.await.map(|_| ()) }
}

/// `session.destroy` que dá para desfazer.
pub fn destroy_session(
    control: &Control,
    session: &SessionId,
) -> impl Future<Output = Result<()>> + Send + use<> {
    let fut = control.request(
        "session.destroy",
        json!({ "session_id": session, "undoable": true }),
    );
    async move { fut.await.map(|_| ()) }
}

/// `client.undo_close`: reabre o último fechado por este client; devolve
/// a sessão e a janela que voltaram.
pub fn undo_close(
    control: &Control,
) -> impl Future<Output = Result<Option<(SessionId, WindowId)>>> + Send + use<> {
    let fut = control.request("client.undo_close", json!({}));
    async move {
        let payload = fut.await?.payload;
        let text = |k: &str| payload.get(k).and_then(Value::as_str).map(str::to_owned);
        Ok(text("session_id")
            .zip(text("window_id"))
            .map(|(s, w)| (SessionId(s), WindowId(w))))
    }
}

/// `session.move`: põe a sessão antes de `before` (`None` = fim). A ordem
/// é do server e vale para todos os clients (chega como `session_moved`).
pub fn move_session(
    control: &Control,
    session: &SessionId,
    before: Option<&SessionId>,
) -> impl Future<Output = Result<()>> + Send + use<> {
    let payload = json!({ "session_id": session, "before_session_id": before });
    let fut = control.request("session.move", payload);
    async move { fut.await.map(|_| ()) }
}

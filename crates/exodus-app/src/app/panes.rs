//! O multiplexador (dono, 2026-12-14; como o Rex): os painéis da aba na
//! tela lado a lado, cada um com a vista dele. O layout é do Rex (a
//! árvore de `session.view`); a casca só desenha (`pane_card.rs`) e pede
//! as mudanças: dividir, fechar, maximizar, foco por direção e
//! redimensionar (atalho ou arrastar a divisória). A view nova volta
//! como `session_view_changed` e refaz a tela.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use exodus_proto::BlockId;
use gpui::{
    AppContext, Bounds, Context, InteractiveElement, Pixels, Window, prelude::FluentBuilder,
};

use super::Root;
use super::live::PaneKey;
use crate::workspace::layout::{Border, Dir};
use crate::workspace::net::{focus_block, new_split, resize_pane, zoom_block};
use crate::workspace::{TabKey, TabKind};

/// Estado do multiplexador na casca.
#[derive(Default)]
pub(super) struct Panes {
    /// O painel focado que a casca seguiu por último (o foco do Rex
    /// mudou = o teclado vai para o painel novo).
    followed: Option<PaneKey>,
    /// A divisória sendo arrastada.
    pub(super) drag: Option<SplitDrag>,
    /// Área estreita: só o painel focado e a cápsula (`pane_narrow.rs`).
    pub(super) narrow: bool,
    /// Onde o painel arrastado cairia (`pane_drag.rs`).
    pub(super) drop: Option<(BlockId, super::pane_drag::Zone)>,
    /// Onde cada divisão foi desenhada (ID → retângulo), do último quadro.
    pub(super) bounds: Rc<RefCell<HashMap<String, Bounds<Pixels>>>>,
    /// Painéis já vistos, para animar só o que acabou de nascer.
    pub(super) births: RefCell<super::pane_split::Births>,
    /// O painel recolhendo antes de fechar (`close_pane`).
    pub(super) closing: Option<(TabKey, BlockId)>,
}

/// Uma divisória sendo arrastada.
#[derive(Debug, Clone)]
pub(super) struct SplitDrag {
    /// A aba.
    pub(super) tab: TabKey,
    /// ID da divisão.
    pub(super) split: String,
    /// Proporção na tela agora (0..1).
    pub(super) ratio: f32,
    /// Mexeu (só então manda ao Rex).
    pub(super) moved: bool,
    /// A divisão é a de um app (a proporção fica no Exodus, não no Rex).
    pub(super) app: Option<crate::workspace::dock::App>,
}

/// O que um pedido de painel faz, para o log.
pub(super) type Pending = std::pin::Pin<Box<dyn Future<Output = exodus_proto::Result<()>> + Send>>;

impl Root {
    /// Antes de desenhar: cria as vistas dos painéis na tela, diz a cada
    /// vista se está na tela (dono do tamanho) e segue o foco do Rex.
    pub(super) fn ensure_pane_views(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.clear_stale_drop(cx);
        self.follow_narrow(window);
        let Some(key) = self.active.clone() else {
            return;
        };
        let Some(tab) = self.ws.tab(&key) else {
            return;
        };
        if !matches!(tab.kind, TabKind::Terminal) {
            return;
        }
        let blocks = tab.visible_blocks();
        let focused = PaneKey::new(&key, tab.block.as_ref());
        for b in &blocks {
            self.pane_view(&key, b.clone(), window, cx);
        }
        let terms: Vec<_> = self
            .views
            .iter()
            .filter_map(|(k, v)| {
                let shown = k.tab == key && k.block.as_ref().is_some_and(|b| blocks.contains(b));
                Some((shown, v.terminal()?.clone()))
            })
            .collect();
        for (shown, t) in terms {
            t.update(cx, |t, cx| t.set_shown(shown, cx));
        }
        self.follow_focus(focused, window, cx);
    }

    /// O Rex mudou o painel focado da aba na tela: o teclado vai junto,
    /// se estava num painel dela (não rouba de busca, diálogo, editor).
    fn follow_focus(&mut self, focused: PaneKey, window: &mut Window, cx: &mut Context<Self>) {
        // Teclado em lugar nenhum (o painel focado acabou de fechar e a
        // vista dele sumiu): volta ao painel focado, mesmo já seguido;
        // sem isso, os atalhos param até um clique.
        let lost = window.focused(cx).is_none();
        if self.panes.followed.as_ref() == Some(&focused) && !lost {
            return;
        }
        let was_here = lost
            || self
                .views
                .iter()
                .any(|(k, v)| k.tab == focused.tab && v.focus_handle(cx).is_focused(window));
        let first = self
            .panes
            .followed
            .as_ref()
            .is_none_or(|f| f.tab != focused.tab);
        self.panes.followed = Some(focused.clone());
        if !(was_here || first) {
            return;
        }
        if let Some(v) = self.views.get(&focused) {
            window.focus(&v.focus_handle(cx), cx);
        }
    }

    /// Clique num painel: o Rex passa a focar o bloco dele (o teclado já
    /// foi pela vista).
    pub(super) fn click_pane(&mut self, key: &TabKey, block: &BlockId, cx: &mut Context<Self>) {
        self.panel.focused = None;
        let focused = self.ws.tab(key).and_then(|t| t.block.as_ref());
        if focused == Some(block) {
            return;
        }
        if let Some(control) = self.control(&key.host) {
            self.send(
                Box::pin(focus_block(&control, &key.session, block)),
                "focar o painel",
                cx,
            );
        }
    }

    /// Pasta do painel `block` de `key` (a do shell, ou a do programa).
    fn pane_dir(&self, key: &TabKey, block: &BlockId) -> Option<String> {
        let pane = self.ws.tab(key)?.pane(block)?;
        pane.cwd
            .clone()
            .or_else(|| pane.process.as_ref()?.cwd.clone())
    }

    /// Pasta do painel focado, se ele é do `host` (caminho de outra
    /// máquina não serve): onde nasce a aba nova.
    pub(super) fn focused_dir(&self, host: &str) -> Option<String> {
        let (key, block) = self.focused_pane().filter(|(k, _)| k.host == host)?;
        self.pane_dir(&key, &block)
    }

    /// A aba na tela e o painel focado dela (só terminal do Rex).
    fn focused_pane(&self) -> Option<(TabKey, BlockId)> {
        let key = self.active.clone().filter(|k| !k.is_local())?;
        let block = self.ws.tab(&key)?.block.clone()?;
        Some((key, block))
    }

    /// Divide o painel `block` (focado, se `None`): à direita, ou embaixo
    /// com `vertical`.
    pub(super) fn split_pane(
        &mut self,
        at: Option<(TabKey, BlockId)>,
        vertical: bool,
        cx: &mut Context<Self>,
    ) {
        let Some((key, block)) = at.or_else(|| self.focused_pane()) else {
            return;
        };
        if let Some(control) = self.control(&key.host) {
            let dir = self.pane_dir(&key, &block);
            let fut = new_split(&control, &key.session, &block, vertical, dir.as_deref());
            self.send(Box::pin(fut), "dividir o painel", cx);
        }
    }

    /// Fecha o painel (focado, se `None`); o último fecha a aba (com as
    /// regras e a confirmação de `close_tab`).
    pub(super) fn close_pane(&mut self, at: Option<(TabKey, BlockId)>, cx: &mut Context<Self>) {
        let Some((key, block)) = at.or_else(|| self.focused_pane()) else {
            if let Some(key) = self.active.clone() {
                self.close_tab(&key, cx);
            }
            return;
        };
        let name = self.ws.tab(&key).and_then(|t| {
            let pane = t
                .layout_panes()
                .into_iter()
                .find(|p| p.block.as_ref() == Some(&block))?;
            super::confirm::busy_name(pane)
        });
        // A última aba que destrói a sessão já pergunta em `close_tab`.
        match name {
            Some(name) if !self.close_asks_destroy(&key) => {
                self.open_confirm(super::confirm::Ask::ClosePane(key, block), name, cx);
            }
            _ => self.close_pane_now(key, block, cx),
        }
    }

    /// Fecha o painel sem perguntar; o último fecha a aba.
    pub(super) fn close_pane_now(&mut self, key: TabKey, block: BlockId, cx: &mut Context<Self>) {
        let single = self.ws.tab(&key).is_none_or(|t| t.panes.is_empty());
        if single {
            return self.close_tab(&key, cx);
        }
        if let Some(control) = self.control(&key.host) {
            self.collapse_then_close(key, block, control, cx);
        }
    }

    /// Maximiza o painel (focado, se `None`) ou volta ao layout.
    pub(super) fn zoom_pane(&mut self, at: Option<(TabKey, BlockId)>, cx: &mut Context<Self>) {
        let Some((key, block)) = at.or_else(|| self.focused_pane()) else {
            return;
        };
        if let Some(control) = self.control(&key.host) {
            let fut = zoom_block(&control, &key.session, &block);
            self.send(Box::pin(fut), "maximizar o painel", cx);
        }
    }

    /// Foca o painel vizinho na direção `dir` (pela árvore, sem dar volta).
    pub(super) fn focus_dir(&mut self, dir: Dir, cx: &mut Context<Self>) {
        let Some((key, block)) = self.focused_pane() else {
            return;
        };
        let next = self
            .ws
            .tab(&key)
            .filter(|t| t.zoomed.is_none())
            .and_then(|t| t.layout.as_ref()?.neighbor(&block, dir).cloned());
        if let Some(next) = next {
            self.click_pane(&key, &next, cx);
        }
    }

    /// Move a divisória mais próxima do painel focado para `dir`.
    pub(super) fn resize_dir(&mut self, dir: Dir, cx: &mut Context<Self>) {
        let Some((key, block)) = self.focused_pane() else {
            return;
        };
        let border = self
            .ws
            .tab(&key)
            .filter(|t| t.zoomed.is_none())
            .and_then(|t| t.layout.as_ref()?.border_for(&block, dir));
        if let Some(border) = border {
            self.send_border(&key, &border, cx);
        }
    }

    /// Manda a divisória nova ao Rex.
    pub(super) fn send_border(&mut self, key: &TabKey, border: &Border, cx: &mut Context<Self>) {
        if let Some(control) = self.control(&key.host) {
            let fut = resize_pane(&control, &key.session, border);
            self.send(Box::pin(fut), "redimensionar o painel", cx);
        }
    }

    /// Enquanto arrasta uma divisória ou a borda do painel, a raiz ouve
    /// o mouse (o arrasto pode sair do elemento que começou).
    pub(super) fn drag_listeners(
        &self,
        d: gpui::Stateful<gpui::Div>,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        d.when(self.panes.drag.is_some(), |d| {
            d.on_mouse_move(cx.listener(Self::on_split_drag))
                .on_mouse_up(
                    gpui::MouseButton::Left,
                    cx.listener(|r, _, _, cx| r.end_split_drag(cx)),
                )
        })
    }

    /// Roda o pedido fora da thread da UI; erro só vai ao log.
    fn send(&self, fut: Pending, what: &'static str, cx: &mut Context<Self>) {
        cx.background_spawn(async move {
            if let Err(e) = fut.await {
                tracing::warn!(error = %e, what, "pedido de painel falhou");
            }
        })
        .detach();
    }
}

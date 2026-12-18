//! A divisão entre dois painéis (`pane_card.rs` desenha os cartões): a
//! proporção anda com mola (DESIGN.md "Movimento"). Dividir abre o painel
//! novo do zero, fechar recolhe o que sai antes de pedir ao Rex, e o
//! atalho ou o duplo clique na alça deslizam até a proporção nova.
//! Arrastando, a divisória segue o mouse sem mola.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use exodus_proto::BlockId;
use gpui::{
    AnimationExt as _, AnyElement, Context, CursorStyle, Div, ElementId, InteractiveElement,
    IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement, SpringAnimation,
    SpringPlayback, Styled, Window, canvas, div, prelude::FluentBuilder, px,
};

use super::pane_card::GAP;
use super::panes::SplitDrag;
use super::{Root, TabKey};
use crate::workspace::Tab;
use crate::workspace::layout::{PaneLayout, PaneSplit, clamp_ratio, to_scaled};
use crate::workspace::net::close_block;
use exodus_proto::Control;

/// Quanto o painel fica recolhido esperando o Rex antes de voltar (o
/// pedido de fechar falhou ou não chegou).
const CLOSING_TIMEOUT: Duration = Duration::from_secs(1);

/// Os painéis já vistos em cada aba, para saber qual acabou de nascer
/// (só esse abre com animação; abrir a aba não anima nada).
#[derive(Default)]
pub(super) struct Births {
    /// Painéis conhecidos por aba.
    known: HashMap<TabKey, HashSet<BlockId>>,
    /// Os que apareceram neste quadro (abas já vistas).
    fresh: HashSet<BlockId>,
}

impl Births {
    /// Começo do quadro da aba `key`: anota os painéis; os que não
    /// estavam lá (e a aba já era conhecida) ficam como recém-nascidos.
    pub(super) fn visit(&mut self, key: &TabKey, tab: &Tab) {
        let blocks: Vec<BlockId> = match &tab.layout {
            Some(l) => l.blocks().into_iter().cloned().collect(),
            None => tab.block.iter().cloned().collect(),
        };
        self.fresh.clear();
        let first = !self.known.contains_key(key);
        let known = self.known.entry(key.clone()).or_default();
        for b in blocks {
            if known.insert(b.clone()) && !first {
                self.fresh.insert(b);
            }
        }
    }

    fn is_fresh(&self, node: &PaneLayout) -> bool {
        matches!(node, PaneLayout::Leaf(b) if self.fresh.contains(b))
    }
}

/// A proporção de onde a mola começa numa divisão que acabou de nascer:
/// o painel novo sai do zero (o lado dele começa vazio).
fn born_from(births: &Births, s: &PaneSplit) -> Option<f32> {
    if births.is_fresh(&s.after) {
        Some(1.0)
    } else if births.is_fresh(&s.before) {
        Some(0.0)
    } else {
        None
    }
}

/// A proporção que recolhe o painel `closing`, se ele é um dos lados.
fn closing_to(closing: &BlockId, s: &PaneSplit) -> Option<f32> {
    let leaf = |n: &PaneLayout| matches!(n, PaneLayout::Leaf(b) if b == closing);
    if leaf(&s.before) {
        Some(0.0)
    } else if leaf(&s.after) {
        Some(1.0)
    } else {
        None
    }
}

/// ID da mola: o da divisão (estável no Rex) ou, sem ele, o primeiro
/// painel do lado de antes.
fn spring_id(s: &PaneSplit) -> ElementId {
    let name = match (&s.id, s.before.first_block()) {
        (Some(id), _) => format!("split-ratio:{id}"),
        (None, Some(b)) => format!("split-ratio-at:{b}"),
        (None, None) => "split-ratio".to_owned(),
    };
    ElementId::Name(name.into())
}

/// Um lado da divisão, com a fatia `grow` do espaço.
fn side(grow: f32, child: AnyElement) -> Div {
    div()
        .flex()
        .flex_basis(px(0.0))
        .flex_grow(grow)
        .min_w_0()
        .min_h_0()
        .child(child)
}

impl Root {
    /// A divisão: os dois lados e a alça no meio, na proporção da mola.
    pub(super) fn split_node(
        &self,
        key: &TabKey,
        s: &PaneSplit,
        (before, after): (AnyElement, AnyElement),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = s.id.clone().unwrap_or_default();
        let dragged = self
            .panes
            .drag
            .as_ref()
            .filter(|d| d.split == id && d.tab == *key)
            .map(|d| d.ratio);
        let closing = self
            .panes
            .closing
            .as_ref()
            .filter(|(t, _)| t == key)
            .and_then(|(_, b)| closing_to(b, s));
        let target = dragged.or(closing).unwrap_or_else(|| s.fraction());
        let mut spring = SpringAnimation::new(crate::motion::LAYOUT)
            .to(target)
            .playback(if dragged.is_some() {
                SpringPlayback::Completed
            } else {
                SpringPlayback::Running
            });
        if let Some(from) = born_from(&self.panes.births.borrow(), s) {
            spring = spring.from(from);
        }
        let divider = self.divider(key, s, id.clone(), cx);
        div()
            .relative()
            .size_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .when(s.vertical, |d| d.flex_col())
            .child(self.bounds_probe(id))
            .with_spring(spring_id(s), spring, move |d, ratio| {
                let ratio = ratio.clamp(0.0, 1.0);
                d.child(side(ratio, before))
                    .child(divider)
                    .child(side(1.0 - ratio, after))
            })
            .into_any_element()
    }

    /// Anota onde a divisão `id` está na tela (o arrasto mede por ela).
    pub(super) fn bounds_probe(&self, id: String) -> impl IntoElement + use<> {
        let bounds = self.panes.bounds.clone();
        canvas(
            move |b, _, _| {
                bounds.borrow_mut().insert(id, b);
            },
            |_, (), _, _| {},
        )
        .absolute()
        .size_full()
    }

    /// A alça entre dois painéis: arrastar move, duplo clique iguala.
    fn divider(&self, key: &TabKey, s: &PaneSplit, id: String, cx: &mut Context<Self>) -> Div {
        let (key, split) = (key.clone(), s.clone());
        let cursor = if s.vertical {
            CursorStyle::ResizeUpDown
        } else {
            CursorStyle::ResizeLeftRight
        };
        div()
            .flex_none()
            .when(s.vertical, |d| d.h(px(GAP)).w_full())
            .when(!s.vertical, |d| d.w(px(GAP)).h_full())
            .cursor(cursor)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if e.click_count >= 2 {
                        if let Some(border) = split.border(0.5) {
                            this.panes.drag = None;
                            this.send_border(&key, &border, cx);
                        }
                        return;
                    }
                    this.panes.drag = Some(SplitDrag {
                        tab: key.clone(),
                        split: id.clone(),
                        ratio: split.fraction(),
                        moved: false,
                        app: None,
                    });
                    cx.notify();
                }),
            )
    }

    /// Arrastando a divisória (a raiz ouve o mouse enquanto dura).
    pub(super) fn on_split_drag(
        &mut self,
        e: &MouseMoveEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if e.pressed_button != Some(MouseButton::Left) {
            return self.end_split_drag(cx);
        }
        let Some(drag) = self.panes.drag.as_ref() else {
            return;
        };
        let Some(b) = self.panes.bounds.borrow().get(&drag.split).copied() else {
            return;
        };
        let vertical = match drag.app {
            Some(app) => self
                .dock(&drag.tab)
                .and_then(|d| d.placement(app))
                .is_some_and(|p| p.side.vertical()),
            None => self
                .ws
                .tab(&drag.tab)
                .and_then(|t| t.layout.as_ref())
                .and_then(|l| l.split(&drag.split))
                .is_some_and(|s| s.vertical),
        };
        let (pos, start, size) = if vertical {
            (e.position.y, b.origin.y, b.size.height)
        } else {
            (e.position.x, b.origin.x, b.size.width)
        };
        let room = f32::from(size) - GAP;
        let Some(drag) = self.panes.drag.as_mut().filter(|_| room > 0.0) else {
            return;
        };
        drag.ratio = clamp_ratio((f32::from(pos - start) - GAP / 2.0) / room);
        drag.moved = true;
        cx.notify();
    }

    /// Soltou a divisória: guarda a proporção e manda ao Rex.
    pub(super) fn end_split_drag(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.panes.drag.take() else {
            return;
        };
        cx.notify();
        if !drag.moved {
            return;
        }
        if let Some(app) = drag.app {
            return self.set_app_ratio(&drag.tab, app, drag.ratio, cx);
        }
        let border = self
            .ws
            .set_split_ratio(&drag.tab, &drag.split, to_scaled(drag.ratio));
        if let Some(border) = border {
            self.send_border(&drag.tab, &border, cx);
        }
    }

    /// Fecha o painel `block` depois de recolher (o lado dele vai a zero
    /// e o cartão some); só então pede ao Rex. Sem animação (movimento
    /// reduzido), pede na hora. O pedido é montado depois da espera: o
    /// `Control` já manda ao montar, não ao aguardar.
    pub(super) fn collapse_then_close(
        &mut self,
        key: TabKey,
        block: BlockId,
        control: Control,
        cx: &mut Context<Self>,
    ) {
        if self
            .panes
            .closing
            .as_ref()
            .is_some_and(|(_, b)| *b == block)
        {
            return;
        }
        let wait = if cx.reduce_motion() {
            Duration::ZERO
        } else {
            crate::motion::COLLAPSE
        };
        let session = key.session.clone();
        self.panes.closing = Some((key, block.clone()));
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            match close_block(&control, &session, &block).await {
                Ok(()) => {
                    let _ =
                        this.update(cx, |r, cx| r.show_undo(super::undo_toast::Closed::Pane, cx));
                }
                Err(e) => tracing::warn!(error = %e, "fechar o painel falhou"),
            }
            // O layout novo do Rex já tirou o painel; se o pedido falhou,
            // ele volta ao lugar.
            cx.background_executor().timer(CLOSING_TIMEOUT).await;
            let _ = this.update(cx, |r, cx| {
                if r.panes.closing.as_ref().is_some_and(|(_, b)| *b == block) {
                    r.panes.closing = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

//! Arrastar um app pelo cabeçalho (como os terminais, `pane_drag.rs`):
//! solto na borda de um terminal ou de outro app, fica daquele lado
//! dele; no meio de outro app, os dois trocam de lugar; rente à borda da
//! área, fica ao lado de tudo. No meio de um terminal vale a borda mais
//! perto (o Rex não troca um terminal por um app). Enquanto arrasta, o
//! lugar acende como no arrasto dos terminais.

use exodus_proto::BlockId;
use gpui::{Bounds, Context, Div, DragMoveEvent, Pixels, Point, SharedString, Styled, div, px};

use super::super::pane_drag::{Zone, zone, zone_overlay};
use super::super::theme::{self, ACCENT};
use super::super::{Root, TabKey};
use crate::workspace::dock::{Anchor, App, Side};

/// Quão rente à borda da área vale como "ao lado de tudo".
const ROOT_EDGE: f32 = 28.0;

/// O app sendo arrastado.
#[derive(Debug, Clone)]
pub(in crate::app) struct AppDrag {
    /// A aba.
    pub(in crate::app) tab: TabKey,
    /// O app.
    pub(in crate::app) app: App,
    /// Nome, para o fantasma.
    pub(in crate::app) label: SharedString,
}

/// O cartão debaixo do mouse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::app) enum Target {
    /// Um terminal.
    Block(BlockId),
    /// Um app.
    App(App),
}

/// Onde o app arrastado cai.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::app) enum DropAt {
    /// Ao lado da área inteira.
    Root(Side),
    /// Num cartão, na zona dele.
    On(Target, Zone),
}

fn side_of(z: Zone) -> Option<Side> {
    match z {
        Zone::Left => Some(Side::Left),
        Zone::Right => Some(Side::Right),
        Zone::Top => Some(Side::Top),
        Zone::Bottom => Some(Side::Bottom),
        Zone::Center => None,
    }
}

/// A borda mais perto do ponto (`x`, `y` em 0..1), sem o meio.
fn nearest(x: f32, y: f32) -> Zone {
    [
        (x, Zone::Left),
        (1.0 - x, Zone::Right),
        (y, Zone::Top),
        (1.0 - y, Zone::Bottom),
    ]
    .into_iter()
    .min_by(|a, b| a.0.total_cmp(&b.0))
    .map_or(Zone::Right, |(_, z)| z)
}

/// O ponto em 0..1 do retângulo.
fn rel(pos: Point<Pixels>, b: Bounds<Pixels>) -> (f32, f32) {
    let x = f32::from(pos.x - b.origin.x) / f32::from(b.size.width).max(1.0);
    let y = f32::from(pos.y - b.origin.y) / f32::from(b.size.height).max(1.0);
    (x, y)
}

/// Rente à borda da área? Qual.
fn root_side(pos: Point<Pixels>, b: Bounds<Pixels>) -> Option<Side> {
    let dist = [
        (f32::from(pos.x - b.origin.x), Side::Left),
        (f32::from(b.origin.x + b.size.width - pos.x), Side::Right),
        (f32::from(pos.y - b.origin.y), Side::Top),
        (f32::from(b.origin.y + b.size.height - pos.y), Side::Bottom),
    ];
    dist.into_iter()
        .filter(|(d, _)| (0.0..ROOT_EDGE).contains(d))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, s)| s)
}

impl Root {
    /// O mouse andou arrastando um app por cima do cartão `target`.
    pub(in crate::app) fn app_drag_move(
        &mut self,
        target: Target,
        e: &DragMoveEvent<AppDrag>,
        cx: &mut Context<Self>,
    ) {
        let pos = e.event.position;
        let mine = |d: &Option<DropAt>| matches!(d, Some(DropAt::On(t, _)) if *t == target);
        let dragged = e.drag(cx).app;
        if !e.bounds.contains(&pos) || target == Target::App(dragged) {
            if mine(&self.panel.app_drop) {
                self.panel.app_drop = None;
                cx.notify();
            }
            return;
        }
        let root = self.panes.bounds.borrow().get("dock-root").copied();
        let now = match root.and_then(|b| root_side(pos, b)) {
            Some(side) => DropAt::Root(side),
            None => {
                let (x, y) = rel(pos, e.bounds);
                let z = match (&target, zone(x, y)) {
                    (Target::Block(_), Zone::Center) => nearest(x, y),
                    (_, z) => z,
                };
                DropAt::On(target, z)
            }
        };
        if self.panel.app_drop.as_ref() != Some(&now) {
            self.panel.app_drop = Some(now);
            cx.notify();
        }
    }

    /// Soltou um app: vai para onde acendeu.
    pub(in crate::app) fn drop_app(&mut self, d: &AppDrag, cx: &mut Context<Self>) {
        let Some(at) = self.panel.app_drop.take() else {
            return;
        };
        let app = d.app;
        self.edit_dock(
            &d.tab,
            |dock| match at {
                DropAt::Root(side) => dock.place(app, Anchor::Root, side),
                DropAt::On(Target::App(other), Zone::Center) => dock.swap(app, other),
                DropAt::On(target, z) => {
                    let side = side_of(z).unwrap_or(Side::Right);
                    let anchor = match target {
                        Target::Block(b) => Anchor::Block(b),
                        Target::App(a) => Anchor::App(a),
                    };
                    dock.place(app, anchor, side);
                }
            },
            cx,
        );
    }

    /// O realce de onde o app cai em cima do cartão `target`.
    pub(in crate::app) fn app_drop_overlay(&self, target: &Target) -> Option<Div> {
        match &self.panel.app_drop {
            Some(DropAt::On(t, z)) if t == target => Some(zone_overlay(*z)),
            _ => None,
        }
    }

    /// O realce de "ao lado de tudo": uma faixa na borda da área.
    pub(in crate::app) fn root_drop_overlay(&self, cx: &Context<Self>) -> Option<Div> {
        let Some(DropAt::Root(side)) = self
            .panel
            .app_drop
            .as_ref()
            .filter(|_| cx.has_active_drag())
        else {
            return None;
        };
        let band = gpui::relative(crate::workspace::dock::ROOT_SIZE);
        let area = div()
            .absolute()
            .rounded(px(10.0))
            .bg(theme::with_alpha(ACCENT >> 8, 0.18))
            .border_2()
            .border_color(theme::with_alpha(ACCENT >> 8, 0.7));
        Some(match side {
            Side::Left => area.top_0().bottom_0().left_0().w(band),
            Side::Right => area.top_0().bottom_0().right_0().w(band),
            Side::Top => area.left_0().right_0().top_0().h(band),
            Side::Bottom => area.left_0().right_0().bottom_0().h(band),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Side, Zone, nearest, root_side};
    use gpui::{Bounds, point, px, size};

    #[test]
    fn meio_do_terminal_vale_a_borda_mais_perto() {
        assert_eq!(nearest(0.45, 0.5), Zone::Left);
        assert_eq!(nearest(0.5, 0.55), Zone::Bottom);
    }

    #[test]
    fn rente_a_borda_da_area() {
        let b = Bounds::new(point(px(0.0), px(0.0)), size(px(800.0), px(600.0)));
        assert_eq!(root_side(point(px(790.0), px(300.0)), b), Some(Side::Right));
        assert_eq!(root_side(point(px(400.0), px(5.0)), b), Some(Side::Top));
        assert_eq!(root_side(point(px(400.0), px(300.0)), b), None);
    }
}

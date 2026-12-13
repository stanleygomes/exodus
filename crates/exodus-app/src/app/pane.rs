//! A lateral numa vista própria e em cache: o terminal ativo redesenha a
//! cada lote que chega e, como a raiz é ancestral dele, ela também; sem o
//! cache, a lateral inteira se refaria junto. A vista só se refaz quando a
//! raiz muda de estado (`Root` avisa por `observe_self`).

use gpui::{
    AnyView, Context, Entity, IntoElement, Render, StyleRefinement, Styled, WeakEntity, Window,
    div, px,
};

use super::{Root, SIDEBAR_W};

/// A vista da lateral (o desenho continua em `Root::sidebar_column`).
pub(super) struct SidebarPane {
    root: WeakEntity<Root>,
}

impl SidebarPane {
    pub(super) const fn new(root: WeakEntity<Root>) -> Self {
        Self { root }
    }
}

impl Render for SidebarPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(root) = self.root.upgrade() else {
            return div().into_any_element();
        };
        root.update(cx, |r, cx| r.sidebar_column(window, cx).into_any_element())
    }
}

/// O elemento da lateral, reaproveitado do quadro anterior se nada mudou.
pub(super) fn cached(pane: &Entity<SidebarPane>) -> impl IntoElement + use<> {
    let style = StyleRefinement::default()
        .w(px(SIDEBAR_W))
        .flex_none()
        .h_full();
    AnyView::from(pane.clone()).cached(style)
}

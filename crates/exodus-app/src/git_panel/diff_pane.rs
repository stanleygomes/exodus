//! O diff num painel ao lado do terminal (dono, 2026-12-14: dentro do
//! painel do Git ficava apertado demais). O estado continua no
//! [`GitView`]: esta vista só desenha o diff dele e se redesenha quando
//! ele muda. Clicar em outro arquivo troca o diff no mesmo painel.

use gpui::{Context, Entity, IntoElement, Render, Subscription, Window};

use super::GitView;

/// A vista do painel do diff.
pub struct DiffPane {
    git: Entity<GitView>,
    /// Ocupa a área toda (os terminais somem até restaurar).
    pub zoomed: bool,
    _watch: Subscription,
}

impl DiffPane {
    /// O painel do diff do `git`.
    pub fn new(git: Entity<GitView>, cx: &mut Context<Self>) -> Self {
        let watch = cx.observe(&git, |_, _, cx| cx.notify());
        Self {
            git,
            zoomed: false,
            _watch: watch,
        }
    }

    /// O Git de onde o diff vem.
    #[must_use]
    pub const fn git(&self) -> &Entity<GitView> {
        &self.git
    }
}

impl Render for DiffPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.git.update(cx, |g, cx| g.diff_pane_body(window, cx))
    }
}

//! Modo compartilhado: a vista usa o control da casca (um por máquina) em
//! vez de abrir o seu. A casca repassa os eventos da sessão
//! ([`TerminalView::hub_event`]) e cuida da reconexão
//! ([`TerminalView::hub_lost`] / [`TerminalView::hub_restored`]).

use exodus_proto::{Control, ControlEvent};
use exodus_term::Term;
use gpui::{Context, Window};

use super::font::TermFont;
use super::{Link, Status, TerminalView};
use crate::connection::{Pick, Target};

impl TerminalView {
    /// Vista do bloco `link.target` sobre o control da casca; abre o stream
    /// na hora.
    pub fn new_shared(
        term: Term,
        link: Link,
        font: TermFont,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let endpoint = link.control.endpoint().clone();
        let pick = Pick {
            session: Some(link.target.session.to_string()),
            shell_options: None,
        };
        let mut view = Self::build(term, endpoint, pick, font, window, cx);
        view.shared = Some(link.target.clone());
        view.attach_link(link, cx);
        view
    }

    /// Sessão e bloco desta vista (modo compartilhado).
    #[must_use]
    pub fn shared_target(&self) -> Option<&Target> {
        self.shared.as_ref()
    }

    /// Um evento do control da casca para a sessão desta vista.
    pub fn hub_event(&mut self, event: ControlEvent, cx: &mut Context<Self>) {
        if let Some(link) = self.link.clone() {
            self.on_control_event(&link, event, cx);
        }
    }

    /// O control da casca caiu: para o stream e espera a volta.
    pub fn hub_lost(&mut self, cx: &mut Context<Self>) {
        self.link = None;
        self.generation += 1;
        self.stream_task = None;
        self.set_status(Status::Reconnecting, cx);
    }

    /// O control da casca voltou: reabre o stream (snapshot novo).
    pub fn hub_restored(&mut self, control: Control, cx: &mut Context<Self>) {
        if let Some(target) = self.shared.clone() {
            self.attach_link(Link { control, target }, cx);
        }
    }
}

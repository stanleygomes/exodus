//! Onde o agente roda (dono, 2026-12-30), na página Agente: este
//! computador ou um dos hosts da lista, com o estado da conexão. Trocar é
//! um clique, a qualquer hora; a conversa do host anterior continua lá.

use gpui::{AnyElement, ClickEvent, Context, IntoElement, SharedString};

use super::SettingsWindow;
use crate::settings::host_form::LineKind;
use crate::settings::widgets::{card, choice, footnote, section};

impl SettingsWindow {
    /// O nome do host escolhido, se não é este computador (o id, se ele
    /// saiu da lista).
    pub(super) fn agent_remote(&self, cx: &gpui::App) -> Option<String> {
        let id = self.live.read(cx).config().moses.host()?.to_owned();
        let lines = self.hosts.read(cx).lines();
        Some(
            lines
                .iter()
                .find(|l| l.id == id)
                .map_or(id, |l| l.label.clone()),
        )
    }

    /// A seção: uma opção por host.
    pub(super) fn place_sections(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let chosen = self.live.read(cx).config().moses.host().map(str::to_owned);
        let lines = self.hosts.read(cx).lines().to_vec();
        let gone = chosen
            .as_ref()
            .is_some_and(|id| !lines.iter().any(|l| &l.id == id));
        let rows = lines
            .into_iter()
            .map(|l| {
                let local = l.kind == LineKind::Local;
                let value = if local { String::new() } else { l.id.clone() };
                let on = chosen.as_deref().unwrap_or_default() == value;
                let label = if local {
                    t!("settings.agent.this_computer").to_owned()
                } else {
                    l.label.clone()
                };
                let click = cx.listener(move |this: &mut Self, _: &ClickEvent, _, cx| {
                    let host = value.clone();
                    this.live
                        .update(cx, |c, cx| c.edit(|c| c.moses.host = host, cx));
                });
                choice(
                    SharedString::from(format!("agent-place-{}", l.id)),
                    label,
                    Some(l.status),
                    on,
                    Box::new(click),
                )
            })
            .collect();
        let mut out = vec![
            section(t!("settings.agent.place")).into_any_element(),
            card(rows).into_any_element(),
        ];
        if gone {
            out.push(footnote(t!("settings.agent.place_gone")).into_any_element());
        }
        out.push(footnote(t!("settings.agent.place_hint")).into_any_element());
        out
    }
}

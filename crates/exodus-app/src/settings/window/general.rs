//! Abas, Energia e Notificações: uma ou duas opções cada.

use exodus_core::config::{CloseLastTab, InhibitSuspend};
use gpui::{AnyElement, Context, ElementId, IntoElement, ParentElement, Styled, div};

use super::SettingsWindow;
use crate::settings::edit::Edit;
use crate::settings::widgets::{card, choice, footnote, row, section, toggle};

impl SettingsWindow {
    pub(super) fn tabs_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let now = self.live.read(cx).config().tabs.close_last;
        let rows = [
            (
                CloseLastTab::CloseSession,
                t!("settings.tabs.close_session"),
            ),
            (CloseLastTab::KeepSession, t!("settings.tabs.keep_session")),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (v, l))| {
            let id = ElementId::NamedInteger("close-last".into(), i as u64);
            choice(id, l, None, now == v, self.on(Edit::CloseLast(v), cx))
        })
        .collect();
        div()
            .flex()
            .flex_col()
            .child(section(t!("settings.tabs.on_close_last")))
            .child(card(rows))
            .into_any_element()
    }

    pub(super) fn power_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.live.read(cx).config().power.clone();
        let inhibit = [
            (InhibitSuspend::Never, t!("settings.power.never")),
            (
                InhibitSuspend::AgentWorking,
                t!("settings.power.agent_working"),
            ),
            (InhibitSuspend::Always, t!("settings.power.always")),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (v, l))| {
            let id = ElementId::NamedInteger("inhibit".into(), i as u64);
            let on = p.inhibit_suspend == v;
            choice(id, l, None, on, self.on(Edit::Inhibit(v), cx))
        })
        .collect();
        let lid = toggle("lid", p.inhibit_lid, self.on(Edit::Lid(!p.inhibit_lid), cx));
        div()
            .flex()
            .flex_col()
            .child(section(t!("settings.power.inhibit")))
            .child(card(inhibit))
            .child(footnote(t!("settings.power.inhibit_hint")))
            .child(section(t!("settings.power.section")))
            .child(card(vec![row(t!("settings.power.lid"), None, lid)]))
            .child(footnote(t!("settings.power.lid_hint")))
            .into_any_element()
    }

    /// Seções separadas (dono, 2026-12-23: tudo junto parecia "tipos de
    /// notificação"): o que avisa no sistema, a busca de versão nova e o
    /// aviso de porta aberta em host remoto (dentro da janela). Som
    /// e "só em segundo plano" só existem com as notificações ligadas.
    pub(super) fn notifications_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let n = self.live.read(cx).config().notifications.clone();
        let mut rows = vec![row(
            t!("settings.notifications.notify"),
            Some(t!("settings.notifications.notify_hint").into()),
            toggle("notify", n.enabled, self.on(Edit::Notify(!n.enabled), cx)),
        )];
        if n.enabled {
            rows.push(row(
                t!("settings.notifications.sound"),
                None,
                toggle("sound", n.sound, self.on(Edit::Sound(!n.sound), cx)),
            ));
            rows.push(row(
                t!("settings.notifications.only_unfocused"),
                Some(t!("settings.notifications.only_unfocused_hint").into()),
                toggle(
                    "unfocused",
                    n.only_unfocused,
                    self.on(Edit::OnlyUnfocused(!n.only_unfocused), cx),
                ),
            ));
        }
        div()
            .flex()
            .flex_col()
            .child(section(t!("settings.notifications.section")))
            .child(card(rows))
            .child(section(t!("settings.notifications.section_updates")))
            .child(card(vec![row(
                t!("settings.notifications.updates"),
                Some(t!("settings.notifications.updates_hint").into()),
                toggle("updates", n.updates, self.on(Edit::Updates(!n.updates), cx)),
            )]))
            .child(section(t!("settings.notifications.section_ports")))
            .child(card(vec![row(
                t!("settings.notifications.ports"),
                Some(t!("settings.notifications.ports_hint").into()),
                toggle("ports", n.ports, self.on(Edit::Ports(!n.ports), cx)),
            )]))
            .into_any_element()
    }
}

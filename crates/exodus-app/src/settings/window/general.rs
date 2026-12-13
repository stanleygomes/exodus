//! Abas, Energia e Notificações: uma ou duas opções cada.

use exodus_core::config::{CloseLastTab, InhibitSuspend};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div};

use super::SettingsWindow;
use crate::settings::edit::Edit;
use crate::settings::widgets::{card, row, section, segmented, toggle};

impl SettingsWindow {
    pub(super) fn tabs_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let now = self.live.read(cx).config().tabs.close_last;
        let choice = segmented(
            "close-last",
            [
                (
                    CloseLastTab::CloseSession,
                    t!("settings.tabs.close_session"),
                ),
                (CloseLastTab::KeepSession, t!("settings.tabs.keep_session")),
            ]
            .into_iter()
            .map(|(v, l)| (l, now == v, self.on(Edit::CloseLast(v), cx)))
            .collect(),
        );
        div()
            .flex()
            .flex_col()
            .child(section(t!("settings.tabs.section_close_last")))
            .child(card(vec![row(
                t!("settings.tabs.on_close_last"),
                None,
                choice,
            )]))
            .into_any_element()
    }

    pub(super) fn power_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.live.read(cx).config().power.clone();
        let choice = segmented(
            "inhibit",
            [
                (InhibitSuspend::Never, t!("settings.power.never")),
                (
                    InhibitSuspend::AgentWorking,
                    t!("settings.power.agent_working"),
                ),
                (InhibitSuspend::Always, t!("settings.power.always")),
            ]
            .into_iter()
            .map(|(v, l)| (l, p.inhibit_suspend == v, self.on(Edit::Inhibit(v), cx)))
            .collect(),
        );
        let lid = toggle("lid", p.inhibit_lid, self.on(Edit::Lid(!p.inhibit_lid), cx));
        div()
            .flex()
            .flex_col()
            .child(section(t!("settings.power.section")))
            .child(card(vec![
                row(
                    t!("settings.power.inhibit"),
                    Some(t!("settings.power.inhibit_hint").into()),
                    choice,
                ),
                row(
                    t!("settings.power.lid"),
                    Some(t!("settings.power.lid_hint").into()),
                    lid,
                ),
            ]))
            .into_any_element()
    }

    pub(super) fn notifications_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let n = self.live.read(cx).config().notifications.clone();
        div()
            .flex()
            .flex_col()
            .child(section(t!("settings.notifications.section")))
            .child(card(vec![
                row(
                    t!("settings.notifications.notify"),
                    Some(t!("settings.notifications.notify_hint").into()),
                    toggle("notify", n.enabled, self.on(Edit::Notify(!n.enabled), cx)),
                ),
                row(
                    t!("settings.notifications.sound"),
                    None,
                    toggle("sound", n.sound, self.on(Edit::Sound(!n.sound), cx)),
                ),
                row(
                    t!("settings.notifications.only_unfocused"),
                    Some(t!("settings.notifications.only_unfocused_hint").into()),
                    toggle(
                        "unfocused",
                        n.only_unfocused,
                        self.on(Edit::OnlyUnfocused(!n.only_unfocused), cx),
                    ),
                ),
            ]))
            .into_any_element()
    }
}

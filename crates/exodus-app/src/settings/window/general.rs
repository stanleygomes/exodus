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
                (CloseLastTab::CloseSession, "Fecha a sessão"),
                (CloseLastTab::KeepSession, "Mantém a sessão vazia"),
            ]
            .into_iter()
            .map(|(v, l)| (l, now == v, self.on(Edit::CloseLast(v), cx)))
            .collect(),
        );
        div()
            .flex()
            .flex_col()
            .child(section("Fechar a última aba"))
            .child(card(vec![row("Ao fechar a última aba", None, choice)]))
            .into_any_element()
    }

    pub(super) fn power_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.live.read(cx).config().power.clone();
        let choice = segmented(
            "inhibit",
            [
                (InhibitSuspend::Never, "Nunca"),
                (InhibitSuspend::AgentWorking, "Agente trabalhando"),
                (InhibitSuspend::Always, "Sempre"),
            ]
            .into_iter()
            .map(|(v, l)| (l, p.inhibit_suspend == v, self.on(Edit::Inhibit(v), cx)))
            .collect(),
        );
        let lid = toggle("lid", p.inhibit_lid, self.on(Edit::Lid(!p.inhibit_lid), cx));
        div()
            .flex()
            .flex_col()
            .child(section("Não deixar o computador dormir"))
            .child(card(vec![
                row(
                    "Impedir suspensão",
                    Some("\"Agente trabalhando\": enquanto alguma aba estiver em working".into()),
                    choice,
                ),
                row(
                    "Ignorar fechar a tampa",
                    Some("só vale junto com a opção acima (logind)".into()),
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
            .child(section("Notificações nativas"))
            .child(card(vec![
                row(
                    "Notificar",
                    Some("agente esperando, terminou, erro e bell".into()),
                    toggle("notify", n.enabled, self.on(Edit::Notify(!n.enabled), cx)),
                ),
                row(
                    "Som",
                    None,
                    toggle("sound", n.sound, self.on(Edit::Sound(!n.sound), cx)),
                ),
                row(
                    "Só com a janela sem foco",
                    Some("o agente esperando resposta avisa sempre".into()),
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

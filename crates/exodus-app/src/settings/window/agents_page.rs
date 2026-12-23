//! Agentes (dono, 2026-12-23): a skill do Exodus para agentes de IA,
//! igual ao `exodus skill install`, mas com o estado de cada agente à
//! vista. Uma linha por agente conhecido (caminho e estado, Instalar ou
//! Atualizar) e "Outro agente", que copia o texto para colar na pasta de
//! skills dele.

use std::path::{Path, PathBuf};

use exodus_cli::skill::{self, SkillAgent, State};
use gpui::{
    AnyElement, ClickEvent, ClipboardItem, Context, IntoElement, ParentElement, SharedString,
    Styled, div,
};

use super::SettingsWindow;
use crate::cli::SKILL;
use crate::settings::widgets::{card, dim, footnote, row, section, small_button};

/// Caminho encurtado para mostrar (`~/...`).
fn short(path: &Path) -> String {
    crate::path_text::shorten_local(&path.to_string_lossy(), 6)
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|h| h.is_absolute())
}

/// A dica da linha: o caminho e, se o agente não está no computador, isso.
fn hint(agent: SkillAgent, home: &Path, path: &Path) -> String {
    if agent.present(home, Path::is_dir) {
        short(path)
    } else {
        t!("settings.agents.not_found", path = short(path))
    }
}

impl SettingsWindow {
    pub(super) fn agents_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(home) = home() else {
            return footnote(t!("cli.skill.no_home")).into_any_element();
        };
        let mut rows: Vec<AnyElement> = SkillAgent::ALL
            .into_iter()
            .map(|agent| self.agent_row(agent, &home, cx))
            .collect();
        rows.push(row(
            t!("settings.agents.other"),
            Some(t!("settings.agents.other_hint").to_owned()),
            small_button(
                "skill-copy",
                t!("settings.agents.copy"),
                Box::new(cx.listener(|this, _: &ClickEvent, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(SKILL.to_owned()));
                    this.skill_note = Some(t!("settings.agents.copied").into());
                    cx.notify();
                })),
            ),
        ));
        div()
            .flex()
            .flex_col()
            .child(footnote(t!("settings.agents.intro")))
            .child(section(t!("settings.agents.section")))
            .child(card(rows))
            .children(self.skill_note.clone().map(footnote))
            .child(footnote(t!("settings.agents.cli")))
            .into_any_element()
    }

    fn agent_row(&self, agent: SkillAgent, home: &Path, cx: &mut Context<Self>) -> AnyElement {
        let path = agent.skill_file(home);
        let label = match skill::state(&path, SKILL) {
            State::Current => {
                return row(
                    agent.label(),
                    Some(hint(agent, home, &path)),
                    dim(t!("settings.agents.installed")).into_any_element(),
                );
            }
            State::Outdated => t!("settings.agents.update"),
            State::Missing => t!("settings.agents.install"),
        };
        let hint = hint(agent, home, &path);
        let button = small_button(
            SharedString::from(format!("skill-{}", agent.name())),
            label,
            Box::new(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.skill_note = skill::write(&path, SKILL)
                    .err()
                    .map(|e| t!("cli.io", error = e).into());
                cx.notify();
            })),
        );
        row(agent.label(), Some(hint), button)
    }
}

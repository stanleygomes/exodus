//! "Importar do VS Code" na tela Atalhos: origem (só as
//! encontradas), as listas "vai entrar", "conflita" (manter ou
//! substituir, por item e todos) e "pulados" com o motivo, e t!("settings.import.apply"),
//! que grava só o `[keybindings]`. Tecla do terminal pede t!("settings.import.confirm").

use exodus_core::keymap::import::{Entry, find_sources, read_plan};
use gpui::{
    AnyElement, ClickEvent, Context, ElementId, IntoElement, ParentElement, Styled, div, px,
};

use super::{SettingsWindow, WARN};
use crate::app::theme;
use crate::settings::import::{
    ImportState, List, Mark, current_text, entry_text, guard_text, skipped_text,
};
use crate::settings::live::LiveConfig;
use crate::settings::widgets::{
    OnClick, card, dim, primary_button, row, section, small_button, toggle,
};

impl SettingsWindow {
    /// "Importar do VS Code": procura as origens (com uma só, já lê).
    pub(super) fn start_import(&mut self, cx: &mut Context<Self>) {
        let home = self
            .live
            .read(cx)
            .store()
            .paths()
            .and_then(|p| p.config_dir().parent().map(std::path::Path::to_path_buf));
        let sources = home.map(|h| find_sources(&h)).unwrap_or_default();
        let one = sources.len() == 1;
        self.import = Some(ImportState::new(sources));
        self.import_done = None;
        if one {
            self.choose_source(0, cx);
        }
        cx.notify();
    }

    fn choose_source(&mut self, index: usize, cx: &mut Context<Self>) {
        let keymap = self.live.read(cx).store().keymap().clone();
        let Some(state) = self.import.as_mut() else {
            return;
        };
        let Some(source) = state.sources.get(index) else {
            return;
        };
        let plan = read_plan(source, &keymap).map_err(|e| crate::i18n::core_text::import_error(&e));
        state.set_plan(index, plan);
        cx.notify();
    }

    fn apply_import(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.import.take() else {
            return;
        };
        let count = state.chosen_count();
        self.live.update(cx, |l: &mut LiveConfig, cx| {
            let merged = state.merged(&l.config().keybindings);
            l.edit(|c| c.keybindings = merged, cx);
        });
        self.import_done = Some(tp!("settings.import.done", count));
        cx.notify();
    }

    fn import_click(
        &self,
        cx: &mut Context<Self>,
        f: impl Fn(&mut ImportState) + 'static,
    ) -> OnClick {
        Box::new(cx.listener(move |this, _: &ClickEvent, _, cx| {
            if let Some(s) = this.import.as_mut() {
                f(s);
                cx.notify();
            }
        }))
    }

    /// A prévia (no lugar da lista enquanto aberta).
    pub(super) fn import_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(state) = &self.import else {
            return div().into_any_element();
        };
        let mut page = div().flex().flex_col().child(self.import_bar(state, cx));
        if state.sources.is_empty() {
            page = page.child(
                div()
                    .pt(px(12.0))
                    .child(dim(t!("settings.import.none_found"))),
            );
        }
        if let Some(e) = &state.error {
            page = page.child(
                div()
                    .pt(px(12.0))
                    .child(dim(t!("settings.import.read_failed", error = e))),
            );
        }
        if state.plan.is_none() {
            return page.into_any_element();
        }
        page = page
            .children(self.entry_list(state, List::Ready, cx))
            .children(self.entry_list(state, List::Conflicts, cx));
        let skipped: Vec<AnyElement> = state
            .skipped()
            .iter()
            .map(|s| row(skipped_text(s), None, div().into_any_element()))
            .collect();
        if !skipped.is_empty() {
            page = page
                .child(section(t!(
                    "settings.import.skipped",
                    count = skipped.len()
                )))
                .child(card(skipped));
        }
        page.into_any_element()
    }

    fn import_bar(&self, state: &ImportState, cx: &mut Context<Self>) -> AnyElement {
        let mut bar = div()
            .pt(px(10.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .child(dim(t!("settings.import.from")));
        for (i, source) in state.sources.iter().enumerate() {
            let name = source.editor.name();
            let label = if state.chosen == Some(i) {
                div().text_color(theme::color(theme::ACCENT)).child(name)
            } else {
                div().child(small_button(
                    ElementId::Name(format!("import-src-{i}").into()),
                    name,
                    Box::new(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.choose_source(i, cx);
                    })),
                ))
            };
            bar = bar.child(label);
        }
        bar = bar.child(div().flex_1());
        if state.plan.is_some() {
            bar = bar.child(primary_button(
                "import-apply",
                t!("settings.import.apply"),
                Box::new(cx.listener(|this, _: &ClickEvent, _, cx| this.apply_import(cx))),
            ));
        }
        bar.child(small_button(
            "import-cancel",
            t!("settings.hosts.cancel"),
            Box::new(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.import = None;
                cx.notify();
            })),
        ))
        .into_any_element()
    }

    fn entry_list(
        &self,
        state: &ImportState,
        list: List,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let entries = state.entries(list);
        if entries.is_empty() {
            return None;
        }
        let (title, on, off) = match list {
            List::Ready => (
                t!("settings.import.will_add"),
                t!("settings.import.check_all"),
                t!("settings.import.uncheck_all"),
            ),
            List::Conflicts => (
                t!("settings.import.conflicts"),
                t!("settings.import.replace_all"),
                t!("settings.import.keep_all"),
            ),
        };
        let all = div()
            .flex()
            .flex_row()
            .gap(px(6.0))
            .child(small_button(
                ElementId::Name(format!("all-on-{title}").into()),
                on,
                self.import_click(cx, move |s| s.set_all(list, true)),
            ))
            .child(small_button(
                ElementId::Name(format!("all-off-{title}").into()),
                off,
                self.import_click(cx, move |s| s.set_all(list, false)),
            ));
        let rows = entries
            .iter()
            .enumerate()
            .map(|(i, e)| self.entry_row(state.mark(list, i), e, list, i, cx))
            .collect();
        Some(
            div()
                .child(
                    section(t!(
                        "settings.import.list_title",
                        title = title,
                        count = entries.len()
                    ))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(all),
                )
                .child(card(rows))
                .into_any_element(),
        )
    }

    fn entry_row(
        &self,
        mark: Mark,
        entry: &Entry,
        list: List,
        i: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = |what: &str| ElementId::Name(format!("imp-{what}-{list:?}-{i}").into());
        if mark == Mark::Asking {
            let buttons = div()
                .flex()
                .flex_row()
                .gap(px(6.0))
                .child(small_button(
                    id("yes"),
                    t!("settings.import.confirm"),
                    self.import_click(cx, move |s| s.confirm(list, i)),
                ))
                .child(small_button(
                    id("no"),
                    t!("settings.hosts.cancel"),
                    self.import_click(cx, move |s| s.toggle(list, i)),
                ));
            return div()
                .border_l_2()
                .border_color(theme::color(WARN))
                .child(row(
                    guard_text(entry),
                    Some(entry_text(entry)),
                    buttons.into_any_element(),
                ))
                .into_any_element();
        }
        let mut hint = vec![entry.command.clone()];
        if list == List::Conflicts {
            hint.push(current_text(entry));
        }
        if entry.guarded {
            hint.push(t!("settings.import.terminal_key").to_owned());
        }
        row(
            entry_text(entry),
            Some(hint.join(" · ")),
            toggle(
                id("on"),
                mark == Mark::On,
                self.import_click(cx, move |s| s.toggle(list, i)),
            ),
        )
    }
}

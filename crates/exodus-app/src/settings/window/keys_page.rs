//! Atalhos (PLAN §7.5): lista completa agrupada, busca (digitar com a
//! página aberta), marca de personalizado, conflito/entrada inválida e
//! "copiar como TOML" por linha. Trocar um atalho: clicar na tecla e
//! apertar a nova (Esc cancela, Backspace desliga); "Padrão" desfaz.
//! Tudo grava no `[keybindings]`, que também dá para editar à mão
//! ("Editar atalhos" abre o `config.toml` numa aba do editor).
//! "Importar do VS Code" abre a prévia (`import_page`).

use std::collections::BTreeMap;

use exodus_core::keymap::rebind::{put, rebind, reset};
use exodus_core::keymap::{Action, Key};
use gpui::{
    AnyElement, ClickEvent, ClipboardItem, Context, ElementId, InteractiveElement, IntoElement,
    KeyDownEvent, Keystroke, ParentElement, SharedString, Styled, div, prelude::FluentBuilder, px,
};

use super::{CloseSettings, SettingsWindow, WARN};
use crate::app::keys::to_key;
use crate::app::theme::{self, ACCENT, TEXT_DIM};
use crate::press::Press;
use crate::settings::live::LiveConfig;
use crate::settings::shortcuts::{Group, Row, filter, issue_text, label, pretty, rows};
use crate::settings::widgets::{card, dim, row, section, small_button};

/// Estado da tela: a busca e a linha esperando a tecla nova.
#[derive(Debug, Default)]
pub(super) struct KeyEdit {
    query: String,
    /// A ação e a tecla que ela tinha (`None` = estava sem tecla).
    recording: Option<(Action, Option<Key>)>,
    /// Recado da última troca (tecla tirada de outra ação, inválida).
    note: Option<String>,
}

impl KeyEdit {
    /// Sair da página cancela a gravação.
    pub(super) fn stop(&mut self) {
        self.recording = None;
        self.note = None;
    }
}

impl SettingsWindow {
    pub(super) fn shortcuts_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let actions = self.key_actions(cx);
        let store = self.live.read(cx).store();
        let issues: Vec<String> = store.issues().iter().map(issue_text).collect();
        let mut page = div().flex().flex_col().child(actions);
        if !issues.is_empty() {
            page = page
                .child(section(t!("settings.keys.section_problems")))
                .child(card(issues.into_iter().map(|t| warn_row(&t)).collect()));
        }
        if self.import.is_some() {
            return page.child(self.import_panel(cx)).into_any_element();
        }
        let all = rows(self.live.read(cx).store().keymap());
        let shown = filter(&all, &self.keys.query);
        page = page
            .child(div().pt(px(10.0)).child(search_box(&self.keys.query)))
            .child(div().pt(px(6.0)).child(dim(t!("settings.keys.how_to"))))
            .children(self.keys.note.clone().map(|n| {
                div()
                    .pt(px(6.0))
                    .text_size(px(12.0))
                    .text_color(theme::color(WARN))
                    .child(n)
            }));
        for group in Group::ALL {
            let mine: Vec<&Row> = shown.iter().copied().filter(|r| r.group == group).collect();
            if mine.is_empty() {
                continue;
            }
            let lines = mine.into_iter().map(|r| self.key_row(r, cx)).collect();
            page = page.child(section(group.title())).child(card(lines));
        }
        if shown.is_empty() {
            page = page.child(
                div()
                    .pt(px(16.0))
                    .child(dim(t!("settings.keys.none_found"))),
            );
        }
        page.into_any_element()
    }

    /// Teclas com a página aberta: gravando, a próxima vira o atalho; senão
    /// digitar busca.
    pub(super) fn shortcuts_key(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) {
        if self.keys.recording.is_some() {
            self.record(&e.keystroke, cx);
        } else if !self.search_key(&e.keystroke, cx) {
            return;
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn search_key(&mut self, k: &Keystroke, cx: &mut Context<Self>) -> bool {
        let plain = !(k.modifiers.control || k.modifiers.alt || k.modifiers.platform);
        let query = &mut self.keys.query;
        match k.key.as_str() {
            "escape" if query.is_empty() => cx.emit(CloseSettings),
            "escape" => query.clear(),
            "w" if k.modifiers.control => cx.emit(CloseSettings),
            "backspace" => {
                query.pop();
            }
            _ if plain => {
                if let Some(text) = &k.key_char {
                    query.push_str(text);
                }
            }
            _ => return false,
        }
        true
    }

    fn record(&mut self, k: &Keystroke, cx: &mut Context<Self>) {
        let Some((action, old)) = self.keys.recording else {
            return;
        };
        let m = &k.modifiers;
        let bare = !(m.control || m.alt || m.platform || m.shift);
        match k.key.as_str() {
            "escape" if bare => self.keys.recording = None,
            "backspace" | "delete" if bare => {
                if let Some(old) = old {
                    self.write_keys(cx, |raw| put(raw, old, Action::None));
                }
                self.keys.stop();
            }
            _ => self.take_key(action, old, k, cx),
        }
    }

    /// A tecla apertada vira o atalho de `action`. Só modificador = segue
    /// esperando; tecla que o terminal precisa (letra sem Ctrl) = recado.
    fn take_key(
        &mut self,
        action: Action,
        old: Option<Key>,
        k: &Keystroke,
        cx: &mut Context<Self>,
    ) {
        let Some(key) = to_key(k) else {
            return;
        };
        if let Err(error) = Key::parse(&key.to_string()) {
            let key = pretty(&key);
            self.keys.note = Some(t!("settings.keys.bad_key", key = key, error = error));
            return;
        }
        let taken = self.live.read(cx).store().keymap().lookup(&key);
        self.write_keys(cx, |raw| rebind(raw, action, old, key));
        self.keys.recording = None;
        self.keys.note = taken.filter(|a| *a != action).map(|a| {
            let (key, action) = (pretty(&key), label(a));
            t!("settings.keys.taken", key = key, action = action)
        });
    }

    fn write_keys(
        &self,
        cx: &mut Context<Self>,
        change: impl FnOnce(&BTreeMap<String, String>) -> BTreeMap<String, String>,
    ) {
        self.live.update(cx, |l: &mut LiveConfig, cx| {
            let next = change(&l.config().keybindings);
            l.edit(|c| c.keybindings = next, cx);
        });
    }

    /// t!("settings.keys.edit") e t!("settings.keys.import_vscode") (e o resultado da última
    /// importação).
    fn key_actions(&self, cx: &mut Context<Self>) -> AnyElement {
        let edit = small_button(
            "edit-keys",
            t!("settings.keys.edit"),
            Box::new(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.live.update(cx, LiveConfig::open_keybindings);
            })),
        );
        let import = small_button(
            "import-vscode",
            t!("settings.keys.import_vscode"),
            Box::new(cx.listener(|this, _: &ClickEvent, _, cx| this.start_import(cx))),
        );
        div()
            .pt(px(10.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .child(edit)
            .when(self.import.is_none(), |d| d.child(import))
            .children(self.import_done.clone().map(dim))
            .into_any_element()
    }

    fn key_row(&self, r: &Row, cx: &mut Context<Self>) -> AnyElement {
        let id = format!("{}-{}", r.action, r.toml);
        let toml = r.toml.clone();
        let copy = small_button(
            ElementId::Name(format!("copy-{id}").into()),
            t!("settings.keys.copy_toml"),
            Box::new(cx.listener(move |_, _: &ClickEvent, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(toml.clone()));
            })),
        );
        let action = r.action;
        let default = r.customized.then(|| {
            small_button(
                ElementId::Name(format!("reset-{id}").into()),
                t!("settings.keys.reset"),
                Box::new(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.write_keys(cx, |raw| reset(raw, action));
                    this.keys.stop();
                    cx.notify();
                })),
            )
        });
        let mut tags = div()
            .flex()
            .flex_row()
            .gap(px(6.0))
            .items_center()
            .child(self.key_pill(r, &id, cx));
        if r.customized {
            tags = tags.child(tag("personalizado", ACCENT));
        }
        if r.disabled {
            tags = tags.child(tag("desligado", 0xffff_ff99));
        }
        let hint = r.conflict.clone().or_else(|| Some(r.action.name()));
        // Botões em toda linha viravam ruído: só com o mouse em cima.
        let group = SharedString::from(format!("key-row-{id}"));
        let buttons = div()
            .invisible()
            .group_hover(group.clone(), |s| s.visible())
            .flex()
            .flex_row()
            .gap(px(6.0))
            .children(default)
            .child(copy);
        div()
            .group(group)
            .child(row(
                r.label.clone(),
                hint,
                div()
                    .flex()
                    .flex_row()
                    .gap(px(10.0))
                    .items_center()
                    .child(buttons)
                    .child(tags)
                    .into_any_element(),
            ))
            .into_any_element()
    }

    /// A tecla, que se clica para trocar; gravando, pede a nova.
    fn key_pill(&self, r: &Row, id: &str, cx: &mut Context<Self>) -> AnyElement {
        let (action, chord) = (r.action, r.chord);
        let recording = self.keys.recording == Some((action, chord));
        let text = if recording {
            t!("settings.keys.press").to_owned()
        } else {
            r.key
                .clone()
                .unwrap_or_else(|| t!("settings.keys.no_key").to_owned())
        };
        div()
            .id(ElementId::Name(format!("key-{id}").into()))
            .px(px(6.0))
            .py(px(1.0))
            .rounded(px(4.0))
            .border_1()
            .border_color(theme::color(if recording { ACCENT } else { 0x0000_0000 }))
            .bg(theme::color(0xffff_ff10))
            .hover(|s| s.bg(theme::color(0xffff_ff1f)))
            .text_size(px(12.0))
            .when(r.disabled && !recording, |d| {
                d.line_through().text_color(theme::color(TEXT_DIM))
            })
            .when(r.key.is_none() || recording, |d| {
                d.text_color(theme::color(TEXT_DIM))
            })
            .on_press(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.keys.recording = Some((action, chord));
                this.keys.note = None;
                cx.notify();
            }))
            .child(text)
            .into_any_element()
    }
}

fn search_box(query: &str) -> impl IntoElement + use<> {
    let text = if query.is_empty() {
        div()
            .text_color(theme::color(TEXT_DIM))
            .child(t!("settings.keys.search"))
    } else {
        div().child(format!("{query}▏"))
    };
    div()
        .h(px(32.0))
        .px(px(10.0))
        .flex()
        .items_center()
        .rounded(px(theme::PILL_RADIUS))
        .bg(theme::color(0x0000_0040))
        .border_1()
        .border_color(theme::color(theme::BORDER))
        .child(text)
}

fn tag(text: &'static str, color: u32) -> impl IntoElement {
    div()
        .text_size(px(10.0))
        .text_color(theme::color(color))
        .child(text)
}

fn warn_row(text: &str) -> AnyElement {
    row(
        text.to_owned(),
        None,
        div()
            .size(px(8.0))
            .rounded_full()
            .bg(theme::color(WARN))
            .into_any_element(),
    )
}

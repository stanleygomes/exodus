//! Agente (dono, 2026-12-30): tudo do agente numa página só. Quem ele é
//! (nome e foto, padrão Moses), o que ele roda (o antigo Moses) e a skill
//! do Exodus para os agentes de IA (a antiga Agentes).

use exodus_core::config::{Moses, Paths};
use exodus_core::moses::Home;
use gpui::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Div, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, PathPromptOptions, SharedString, Stateful, Styled, div,
    prelude::FluentBuilder, px,
};

use super::SettingsWindow;
use crate::app::theme::{self, ACCENT, BORDER, TEXT_DIM};
use crate::moses::face;
use crate::press::Press as _;
use crate::settings::widgets::{card, footnote, primary_button, section, small_button};

/// O maior nome aceito (cabe na linha da lateral).
const NAME_MAX: usize = 32;
/// O rosto no cartão de identidade.
const FACE: f32 = 64.0;

/// O estado da identidade.
#[derive(Default)]
pub(super) struct AgentEdit {
    /// O nome enquanto se digita (`None` = mostrando o salvo).
    name: Option<String>,
    /// Recado embaixo (salvo, foto que não deu).
    note: Option<SharedString>,
}

/// O que a tecla fez num campo de texto.
pub(super) enum FieldKey {
    /// Mudou o texto (ou só o cursor piscou).
    Typed,
    /// Enter.
    Save,
    /// Esc.
    Cancel,
    /// Não era do campo.
    Ignored,
}

/// Teclado num campo aberto: digitar, apagar, Ctrl+V cola, Enter e Esc.
pub(super) fn type_into(field: &mut String, e: &KeyDownEvent, cx: &App) -> FieldKey {
    let k = &e.keystroke;
    if k.modifiers.control && k.key == "v" {
        if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
            field.push_str(&text.replace('\n', " "));
        }
        return FieldKey::Typed;
    }
    match k.key.as_str() {
        "escape" => FieldKey::Cancel,
        "enter" => FieldKey::Save,
        "backspace" => {
            field.pop();
            FieldKey::Typed
        }
        _ if k.modifiers.control || k.modifiers.alt || k.modifiers.platform => FieldKey::Ignored,
        _ => match &k.key_char {
            Some(text) => {
                field.push_str(text);
                FieldKey::Typed
            }
            None => FieldKey::Ignored,
        },
    }
}

/// A caixa de um campo de texto (o clique fica com quem monta).
pub(super) fn text_field(
    id: &'static str,
    text: &str,
    placeholder: &'static str,
    editing: bool,
) -> Stateful<Div> {
    let shown = if text.is_empty() {
        div().text_color(theme::color(TEXT_DIM)).child(placeholder)
    } else {
        div().child(text.to_owned())
    };
    div()
        .id(id)
        .flex_1()
        .min_w_0()
        .h(px(28.0))
        .px(px(8.0))
        .flex()
        .flex_row()
        .items_center()
        .overflow_hidden()
        .rounded(px(6.0))
        .border_1()
        .border_color(theme::color(if editing { ACCENT } else { BORDER }))
        .bg(theme::color(0x0000_0040))
        .text_size(px(12.5))
        .child(shown.truncate())
        .when(editing, |d| {
            d.child(div().text_color(theme::color(ACCENT)).child("▏"))
        })
}

fn home() -> Option<Home> {
    Paths::from_env().ok().map(|p| Home::new(&p))
}

impl SettingsWindow {
    fn agent_config(&self, cx: &App) -> Moses {
        self.live.read(cx).config().moses.clone()
    }

    pub(super) fn agent_page(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let name = self.agent_config(cx).name().to_owned();
        div()
            .flex()
            .flex_col()
            .child(footnote(t!("settings.agent.intro", name = name)))
            .child(section(t!("settings.agent.identity")))
            .child(card(vec![self.identity_row(cx)]))
            .child(footnote(t!("settings.agent.identity_hint")))
            .children(self.agent.note.clone().map(footnote))
            .children(self.place_sections(cx))
            .children(self.moses_sections(cx))
            .children(self.skill_sections(cx))
            .into_any_element()
    }

    /// O rosto à esquerda; o nome e os botões da foto à direita.
    fn identity_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let config = self.agent_config(cx);
        let choose = small_button(
            "agent-photo",
            t!("settings.agent.photo_choose"),
            Box::new(cx.listener(|this, _: &ClickEvent, _, cx| this.choose_photo(cx))),
        );
        let reset = config.avatar().is_some().then(|| {
            small_button(
                "agent-photo-reset",
                t!("settings.agent.photo_reset"),
                Box::new(cx.listener(|this, _: &ClickEvent, _, cx| this.reset_photo(cx))),
            )
        });
        let buttons = div()
            .flex()
            .flex_row()
            .gap(px(6.0))
            .child(choose)
            .children(reset);
        let face = div()
            .id("agent-face")
            .cursor_pointer()
            .on_press(cx.listener(|this, _: &ClickEvent, _, cx| this.choose_photo(cx)))
            .child(face::avatar(FACE, config.avatar().as_deref()));
        div()
            .p(px(12.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(14.0))
            .child(face)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(self.name_row(cx))
                    .child(buttons),
            )
            .into_any_element()
    }

    /// O campo do nome, já com o nome de agora; enquanto edita, Salvar e
    /// Cancelar ao lado (Enter e Esc também valem).
    fn name_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let editing = self.agent.name.is_some();
        let text = self
            .agent
            .name
            .clone()
            .unwrap_or_else(|| self.agent_config(cx).name().to_owned());
        let field = text_field("agent-name", &text, Moses::DEFAULT_NAME, editing).on_press(
            cx.listener(|this, _: &ClickEvent, _, cx| {
                if this.agent.name.is_none() {
                    this.moses_close_field();
                    this.agent.name = Some(this.agent_config(cx).name().to_owned());
                }
                cx.notify();
            }),
        );
        let actions = editing.then(|| {
            let save = primary_button(
                "agent-name-save",
                t!("settings.agent.name_save"),
                Box::new(cx.listener(|this, _: &ClickEvent, _, cx| {
                    let text = this.agent.name.clone().unwrap_or_default();
                    this.save_name(&text, cx);
                })),
            );
            let cancel = small_button(
                "agent-name-cancel",
                t!("settings.agent.name_cancel"),
                Box::new(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.agent.name = None;
                    cx.notify();
                })),
            );
            [save, cancel]
        });
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .child(field)
            .children(actions.into_iter().flatten())
            .into_any_element()
    }

    /// Salva o nome; vazio (ou o padrão) volta a ser Moses.
    fn save_name(&mut self, text: &str, cx: &mut Context<Self>) {
        let name: String = text.trim().chars().take(NAME_MAX).collect();
        let stored = if name == Moses::DEFAULT_NAME {
            String::new()
        } else {
            name
        };
        self.agent.name = None;
        self.agent.note = Some(t!("settings.agent.name_saved").into());
        self.live
            .update(cx, |l, cx| l.edit(|c| c.moses.name = stored, cx));
        cx.notify();
    }

    /// Abre o seletor de arquivos do sistema e copia a imagem escolhida.
    fn choose_photo(&mut self, cx: &mut Context<Self>) {
        let Some(home) = home() else { return };
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t!("settings.agent.photo_pick").into()),
        });
        cx.spawn(async move |this, cx| {
            let path = match picked.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Err(e)) => {
                    tracing::warn!(error = %e, "agente: seletor de arquivos não abriu");
                    let note = t!("settings.agent.photo_failed", error = e);
                    let _ = this.update(cx, |w, cx| w.photo_note(note, cx));
                    return;
                }
                _ => None,
            };
            let Some(path) = path else { return };
            let saved = cx
                .background_spawn(async move { home.set_photo(&path) })
                .await;
            let _ = this.update(cx, |w, cx| match saved {
                Ok(copy) => {
                    let copy = copy.to_string_lossy().into_owned();
                    w.agent.note = None;
                    w.live
                        .update(cx, |l, cx| l.edit(|c| c.moses.avatar = copy, cx));
                    cx.notify();
                }
                Err(e) => w.photo_note(t!("settings.agent.photo_failed", error = e), cx),
            });
        })
        .detach();
    }

    fn photo_note(&mut self, note: String, cx: &mut Context<Self>) {
        self.agent.note = Some(note.into());
        cx.notify();
    }

    /// Volta ao rosto padrão.
    fn reset_photo(&mut self, cx: &mut Context<Self>) {
        if let Some(home) = home() {
            home.clear_photo();
        }
        self.agent.note = None;
        self.live
            .update(cx, |l, cx| l.edit(|c| c.moses.avatar = String::new(), cx));
        cx.notify();
    }

    /// Teclado da página: o campo do nome ou o do comando.
    /// Diz se a tecla era de um campo.
    pub(super) fn agent_key(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let Some(field) = &mut self.agent.name else {
            return self.moses_key(e, cx);
        };
        match type_into(field, e, cx) {
            FieldKey::Ignored => return false,
            FieldKey::Typed => {}
            FieldKey::Cancel => self.agent.name = None,
            FieldKey::Save => {
                let text = field.clone();
                self.save_name(&text, cx);
            }
        }
        cx.stop_propagation();
        cx.notify();
        true
    }

    /// Fecha o campo do nome (o do comando abriu).
    pub(super) fn agent_close_field(&mut self) {
        self.agent.name = None;
    }
}

//! Configurações › Hosts: as máquinas com o estado da conexão, adicionar
//! por endereço, renomear e remover. A lista é a do Rex principal (o
//! local): cada edição vira `hosts.put`/`hosts.remove` lá (pela casca,
//! `app/fleet.rs`). Declarados no config do Rex ficam somente leitura.

use crate::press::Press;
use exodus_core::hosts::HostEdit;
use gpui::{
    AnyElement, ClickEvent, Context, Entity, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, SharedString, Styled, div, prelude::FluentBuilder, px,
};

use super::{SettingsWindow, WARN};
use crate::app::LOCAL_HOST;
use crate::app::theme::{self, ACCENT, BORDER, TEXT_DIM};
use crate::settings::host_form::{Field, HostForm, HostLine, LineKind, Mode, Tone};
use crate::settings::hosts::HostDirectory;
use crate::settings::widgets::{OnClick, card, dim, row, section, small_button};

/// Verde do "conectado".
const GOOD: u32 = 0x22_c55eff;
/// Vermelho do erro.
const BAD: u32 = 0xef_4444ff;

impl SettingsWindow {
    /// A casca mudou a lista ou o estado; edição concluída fecha o form.
    pub(super) fn hosts_changed(&mut self, dir: Entity<HostDirectory>, cx: &mut Context<Self>) {
        let done = dir.read(cx).done();
        if done != self.seen_done {
            self.seen_done = done;
            self.form = None;
            self.confirm_remove = None;
        }
        cx.notify();
    }

    pub(super) fn hosts_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let lines = self.hosts.read(cx).lines().to_vec();
        let mut rows = Vec::new();
        for l in &lines {
            rows.push(self.host_row(l, cx));
            // Renomear abre logo abaixo da máquina, à vista (lá embaixo, em
            // "Adicionar", ficava fora da tela e parecia não funcionar).
            if let Some(form) = self
                .form
                .as_ref()
                .filter(|f| f.mode == Mode::Rename(l.id.clone()))
            {
                rows.extend(self.form_rows(form, cx));
            }
        }
        let dir = self.hosts.read(cx);
        let diags: Vec<AnyElement> = dir
            .diagnostics()
            .iter()
            .map(|d| {
                let hint = d.source.clone();
                row(
                    d.message.clone(),
                    hint,
                    dot(if d.is_error() { BAD } else { WARN }),
                )
            })
            .collect();
        let error = dir
            .error()
            .map(|e| t!("settings.hosts.rex_refused", error = e));
        div()
            .flex()
            .flex_col()
            .child(section(t!("settings.hosts.section_machines")))
            .child(card(rows))
            .when(!diags.is_empty(), |d| {
                d.child(section(t!("settings.hosts.section_rex_warnings")))
                    .child(card(diags))
            })
            .child(section(t!("settings.hosts.section_add")))
            .child(self.add_card(cx))
            .when_some(error, |d, e| d.child(div().pt(px(8.0)).child(warn_text(e))))
            .child(section(t!("settings.hosts.section_primary")))
            .child(card(vec![row(
                t!("settings.hosts.home_this"),
                Some(t!("settings.hosts.home_hint").into()),
                div().into_any_element(),
            )]))
            .into_any_element()
    }

    fn host_row(&self, line: &HostLine, cx: &mut Context<Self>) -> AnyElement {
        let color = match line.tone {
            Tone::Good => GOOD,
            Tone::Waiting => WARN,
            Tone::Bad => BAD,
        };
        // O status (às vezes uma frase longa de erro) encolhe e corta; o
        // nome da máquina nunca.
        let state = div()
            .flex_shrink_1()
            .min_w_0()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .child(dot(color))
            .child(dim(line.status.clone()).min_w_0().truncate());
        let actions = match line.kind {
            LineKind::Local => vec![
                dim(t!("settings.hosts.this_machine")).into_any_element(),
                self.rename_button(line, cx),
            ],
            LineKind::Declared => vec![dim(t!("settings.hosts.read_only")).into_any_element()],
            LineKind::Remote => self.row_actions(line, cx),
        };
        let control = div()
            .min_w_0()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(10.0))
            .child(state)
            .children(actions)
            .into_any_element();
        row(line.label.clone(), Some(line.address.clone()), control)
    }

    /// t!("settings.hosts.rename"): abre o formulário só com o nome, já preenchido.
    fn rename_button(&self, line: &HostLine, cx: &mut Context<Self>) -> AnyElement {
        let (id, label) = (line.id.clone(), line.label.clone());
        small_button(
            SharedString::from(format!("rename:{id}")),
            t!("settings.hosts.rename"),
            self.click(cx, move |w, _| {
                w.form = Some(HostForm::rename(&id, &label));
            }),
        )
    }

    fn row_actions(&self, line: &HostLine, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let rename = self.rename_button(line, cx);
        let id = line.id.clone();
        let asking = self.confirm_remove.as_deref() == Some(id.as_str());
        let remove = small_button(
            SharedString::from(format!("remove:{id}")),
            if asking {
                t!("settings.hosts.confirm")
            } else {
                t!("settings.hosts.remove")
            },
            self.click(cx, move |w, cx| {
                if w.confirm_remove.as_deref() == Some(id.as_str()) {
                    w.confirm_remove = None;
                    let edit = HostEdit::Remove(id.clone());
                    w.hosts.update(cx, |d, cx| d.request(edit, cx));
                } else {
                    w.confirm_remove = Some(id.clone());
                }
            }),
        );
        vec![rename, remove]
    }

    fn add_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(form) = self.form.as_ref().filter(|f| f.mode == Mode::Add) else {
            let open = small_button(
                "host-add",
                t!("settings.hosts.section_add"),
                self.click(cx, |w, _| w.form = Some(HostForm::add())),
            );
            return card(vec![row(
                t!("settings.hosts.by_address"),
                Some(t!("settings.hosts.by_address_hint").into()),
                open,
            )])
            .into_any_element();
        };
        card(self.form_rows(form, cx)).into_any_element()
    }

    /// As linhas do formulário (nome, endereços, botões).
    fn form_rows(&self, form: &HostForm, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let title = match &form.mode {
            Mode::Add => t!("settings.hosts.name"),
            Mode::Rename(_) => t!("settings.hosts.new_name"),
        };
        let hint = (form.mode == Mode::Rename(LOCAL_HOST.to_owned()))
            .then(|| t!("settings.hosts.label_hint").into());
        let mut rows = vec![row(
            title,
            hint,
            self.field(form, Field::Label, "studio", cx),
        )];
        if form.has_endpoints() {
            rows.push(row(
                t!("settings.hosts.addresses"),
                Some(t!("settings.hosts.addresses_hint").into()),
                self.field(form, Field::Endpoints, "studio.example.ts.net", cx),
            ));
        }
        rows.push(self.form_buttons(form, cx));
        rows
    }

    fn form_buttons(&self, form: &HostForm, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.hosts.read(cx).busy();
        let note = form.error.clone().map(warn_text).unwrap_or_else(|| {
            dim(if busy {
                t!("settings.hosts.sending")
            } else {
                t!("settings.hosts.form_keys")
            })
        });
        let save = small_button(
            "host-save",
            t!("settings.hosts.save"),
            self.click(cx, |w, cx| w.submit_form(cx)),
        );
        let cancel = small_button(
            "host-cancel",
            t!("settings.hosts.cancel"),
            self.click(cx, |w, _| w.form = None),
        );
        div()
            .px(px(12.0))
            .py(px(8.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .child(div().flex_1().child(note))
            .child(cancel)
            .child(save)
            .into_any_element()
    }

    fn field(
        &self,
        form: &HostForm,
        which: Field,
        placeholder: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let text = match which {
            Field::Label => form.label.clone(),
            Field::Endpoints => form.endpoints.clone(),
        };
        let focused = form.field == which;
        let shown = if text.is_empty() {
            div().text_color(theme::color(TEXT_DIM)).child(placeholder)
        } else {
            div().child(text)
        };
        div()
            .id(SharedString::from(format!("field:{which:?}")))
            .w(px(260.0))
            .h(px(26.0))
            .px(px(8.0))
            .flex()
            .flex_row()
            .items_center()
            .overflow_hidden()
            .rounded(px(6.0))
            .border_1()
            .border_color(theme::color(if focused { ACCENT } else { BORDER }))
            .bg(theme::color(0x0000_0040))
            .on_press(cx.listener(move |w, _: &ClickEvent, _, cx| {
                if let Some(f) = &mut w.form {
                    f.field = which;
                }
                cx.notify();
            }))
            .child(shown.truncate())
            .when(focused, |d| {
                d.child(div().text_color(theme::color(ACCENT)).child("▏"))
            })
            .into_any_element()
    }

    /// Teclado com o formulário aberto: digitar, apagar, Tab, Enter, Esc,
    /// Ctrl+V (ou Ctrl+Shift+V) cola.
    pub(super) fn form_key(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        let paste = k.modifiers.control && k.key == "v";
        let Some(form) = &mut self.form else { return };
        match k.key.as_str() {
            _ if paste => {
                if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                    form.type_text(&text);
                }
            }
            "escape" => self.form = None,
            "enter" => self.submit_form(cx),
            "tab" => form.next_field(),
            "backspace" => form.backspace(),
            _ if k.modifiers.control || k.modifiers.alt || k.modifiers.platform => return,
            _ => match &k.key_char {
                Some(text) => form.type_text(text),
                None => return,
            },
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn submit_form(&mut self, cx: &mut Context<Self>) {
        if let Some(form) = self
            .form
            .take_if(|f| f.mode == Mode::Rename(LOCAL_HOST.to_owned()))
        {
            // O Rex não tem nome para o próprio server: fica no config
            // (`[hosts] this_machine_label`), só a seção.
            let label = form.label.trim().to_owned();
            self.live.update(cx, |l, cx| {
                l.edit(|c| c.hosts.this_machine_label = label, cx)
            });
            cx.notify();
            return;
        }
        let sync = self.hosts.read(cx).sync().clone();
        let Some(form) = &mut self.form else { return };
        if let Some(edit) = form.submit(&sync) {
            self.hosts.update(cx, |d, cx| d.request(edit, cx));
        }
        cx.notify();
    }

    fn click(
        &self,
        cx: &mut Context<Self>,
        f: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> OnClick {
        Box::new(cx.listener(move |w, _: &ClickEvent, _, cx| {
            f(w, cx);
            cx.notify();
        }))
    }
}

fn dot(color: u32) -> AnyElement {
    div()
        .size(px(8.0))
        .rounded_full()
        .bg(theme::color(color))
        .into_any_element()
}

fn warn_text(text: impl Into<SharedString>) -> gpui::Div {
    div()
        .text_size(px(12.0))
        .text_color(theme::color(WARN))
        .child(text.into())
}

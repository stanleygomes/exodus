//! O que o agente roda (PLAN § 7.9, no padrão da página Agentes do Sinai),
//! na página Agente: os agentes de IA achados no computador (um clique
//! configura), o comando (`[moses] command`), modelo e effort escritos no
//! próprio comando, "pular permissões", a pasta e o "Testar".

use exodus_core::moses::MosesError;
use exodus_core::moses::command::{MosesCommand, known};
use exodus_core::moses::tune::{CLAUDE_MODELS, EFFORTS, Tune, pretty};
use gpui::{
    AnyElement, AppContext as _, ClickEvent, Context, IntoElement, KeyDownEvent, ParentElement,
    SharedString, Styled, div, px,
};

use super::SettingsWindow;
use super::agent_page::{FieldKey, text_field, type_into};
use crate::press::Press as _;
use crate::settings::widgets::{card, choice, footnote, row, section, small_button, toggle};

/// O estado da página.
#[derive(Default)]
pub(super) struct MosesEdit {
    /// O texto do campo enquanto se digita (`None` = mostrando o salvo).
    field: Option<String>,
    /// Recado embaixo (salvo, erro, resultado do Testar).
    note: Option<SharedString>,
    /// Os agentes conhecidos e se estão no `PATH` (lido ao abrir).
    found: Vec<(&'static str, bool)>,
}

/// Está no `PATH`?
fn on_path(name: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(name).is_file()))
}

/// O nome de um effort no idioma da interface.
fn effort_name(effort: &str) -> &'static str {
    match effort {
        "low" => t!("settings.moses.effort_low"),
        "medium" => t!("settings.moses.effort_medium"),
        "high" => t!("settings.moses.effort_high"),
        "xhigh" => t!("settings.moses.effort_xhigh"),
        _ => t!("settings.moses.effort_max"),
    }
}

/// O texto de um erro do comando.
fn error_text(e: &MosesError) -> String {
    match e {
        MosesError::UnknownAgent(a) => t!("settings.moses.unknown_agent", agent = a),
        MosesError::Quote => t!("settings.moses.quote").to_owned(),
        MosesError::NotConfigured => t!("settings.moses.need_agent").to_owned(),
        other => other.to_string(),
    }
}

impl SettingsWindow {
    fn moses_command(&self, cx: &Context<Self>) -> String {
        self.live.read(cx).config().moses.command.clone()
    }

    /// As seções do que o agente roda, na página Agente.
    pub(super) fn moses_sections(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if self.moses.found.is_empty() {
            self.moses.found = known().map(|n| (n, on_path(n))).collect();
        }
        let command = self.moses_command(cx);
        let skip = self.live.read(cx).config().moses.skip_permissions;
        let mut agents: Vec<AnyElement> = self
            .moses
            .found
            .clone()
            .into_iter()
            .map(|k| self.moses_agent_row(k, &command, cx))
            .collect();
        agents.push(self.moses_off_row(&command, cx));
        let skip_row = row(
            t!("settings.moses.skip"),
            Some(t!("settings.moses.skip_hint").to_owned()),
            toggle(
                "moses-skip",
                skip,
                Box::new(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.live.update(cx, |l, cx| {
                        l.edit(|c| c.moses.skip_permissions = !skip, cx);
                    });
                })),
            ),
        );
        let mut out = vec![
            section(t!("settings.moses.agent")).into_any_element(),
            card(agents).into_any_element(),
        ];
        out.extend(self.moses_tune(&command, cx));
        out.extend([
            section(t!("settings.moses.permissions")).into_any_element(),
            card(vec![skip_row]).into_any_element(),
            section(t!("settings.moses.command")).into_any_element(),
            card(vec![self.moses_field_row(&command, cx)]).into_any_element(),
            footnote(t!("settings.moses.command_hint")).into_any_element(),
        ]);
        if let Some(host) = self.agent_remote(cx) {
            out.push(footnote(t!("settings.agent.command_there", host = host)).into_any_element());
        }
        out.extend(
            self.moses
                .note
                .clone()
                .map(|n| footnote(n).into_any_element()),
        );
        out.extend([
            section(t!("settings.moses.folder")).into_any_element(),
            card(vec![self.moses_folder_row(cx)]).into_any_element(),
        ]);
        out
    }

    /// Fecha o campo do comando (o do nome abriu).
    pub(super) fn moses_close_field(&mut self) {
        self.moses.field = None;
    }

    /// Um agente conhecido: um clique já configura.
    fn moses_agent_row(
        &self,
        (name, found): (&'static str, bool),
        command: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let now = MosesCommand::parse(command).ok().map(|c| c.name());
        let detail = if found {
            t!("settings.moses.found")
        } else {
            t!("settings.moses.not_found")
        };
        let on = now.as_deref() == Some(name);
        // Já escolhido, o clique não apaga um wrapper (`op run -- claude`).
        let click = cx.listener(move |this: &mut Self, _: &ClickEvent, _, cx| {
            if !on {
                this.moses.field = None;
                this.save_moses(name.to_owned(), cx);
            }
        });
        choice(
            SharedString::from(format!("moses-agent-{name}")),
            name,
            Some(detail.to_owned()),
            on,
            Box::new(click),
        )
    }

    /// "Desligado": sem agente, o Moses mostra o convite para configurar.
    fn moses_off_row(&self, command: &str, cx: &mut Context<Self>) -> AnyElement {
        let off = matches!(MosesCommand::parse(command), Err(MosesError::NotConfigured));
        let click = cx.listener(|this: &mut Self, _: &ClickEvent, _, cx| {
            this.moses.field = None;
            this.save_moses(String::new(), cx);
        });
        choice(
            "moses-agent-off",
            t!("settings.moses.off"),
            Some(t!("settings.moses.off_hint").to_owned()),
            off,
            Box::new(click),
        )
    }

    fn moses_field_row(&self, command: &str, cx: &mut Context<Self>) -> AnyElement {
        let editing = self.moses.field.is_some();
        let text = self
            .moses
            .field
            .clone()
            .unwrap_or_else(|| command.to_owned());
        let field = text_field(
            "moses-field",
            &text,
            t!("settings.moses.placeholder"),
            editing,
        )
        .on_press(cx.listener(|this, _: &ClickEvent, _, cx| {
            if this.moses.field.is_none() {
                this.agent_close_field();
                this.moses.field = Some(this.moses_command(cx));
            }
            cx.notify();
        }));
        // O "Testar" roda aqui: com o agente em outro host, não diria nada
        // de lá.
        let remote = self.agent_remote(cx).is_some();
        let test = (!remote).then(|| {
            small_button(
                "moses-test",
                t!("settings.moses.test"),
                Box::new(cx.listener(|this, _: &ClickEvent, _, cx| this.test_moses(cx))),
            )
        });
        div()
            .p(px(10.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .child(field)
            .children(test)
            .into_any_element()
    }

    /// Modelo e effort (só para quem o Moses sabe escrever no comando).
    fn moses_tune(&self, command: &str, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(tune) = Tune::read(command) else {
            return Vec::new();
        };
        let claude = MosesCommand::parse(command).is_ok_and(|c| c.name() == "claude");
        let mut out = Vec::new();
        if claude {
            let models = std::iter::once(None).chain(CLAUDE_MODELS.map(Some));
            let rows = models
                .map(|m| self.tune_choice("model", m, tune.model.as_deref() == m, command, cx))
                .collect();
            out.push(section(t!("settings.moses.model")).into_any_element());
            out.push(card(rows).into_any_element());
        }
        if claude && Tune::has_effort(command) {
            let efforts = std::iter::once(None).chain(EFFORTS.map(Some));
            let rows = efforts
                .map(|e| self.tune_choice("effort", e, tune.effort.as_deref() == e, command, cx))
                .collect();
            out.push(section(t!("settings.moses.effort")).into_any_element());
            out.push(card(rows).into_any_element());
        }
        out
    }

    fn tune_choice(
        &self,
        kind: &'static str,
        value: Option<&'static str>,
        on: bool,
        command: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let label = match (kind, value) {
            (_, None) => t!("settings.moses.default").to_owned(),
            ("model", Some(m)) => pretty(m),
            (_, Some(e)) => effort_name(e).to_owned(),
        };
        let command = command.to_owned();
        let click = cx.listener(move |this: &mut Self, _: &ClickEvent, _, cx| {
            let mut tune = Tune::read(&command).unwrap_or_default();
            let v = value.map(str::to_owned);
            if kind == "model" {
                tune.model = v;
            } else {
                tune.effort = v;
            }
            if let Some(text) = tune.write(&command) {
                this.save_moses(text, cx);
            }
        });
        let id = SharedString::from(format!("moses-{kind}-{}", value.unwrap_or("default")));
        choice(id, label, None, on, Box::new(click))
    }

    fn moses_folder_row(&self, cx: &mut Context<Self>) -> AnyElement {
        if let Some(host) = self.agent_remote(cx) {
            let shown = format!("~/{}", exodus_core::moses::bundle::REMOTE_DIR);
            let there = t!("settings.agent.folder_there", host = host);
            return row(
                t!("settings.moses.folder_label"),
                Some(format!("{shown} · {there}")),
                div().into_any_element(),
            );
        }
        let dir = exodus_core::config::Paths::from_env()
            .ok()
            .map(|p| exodus_core::moses::Home::new(&p).dir().to_owned());
        let shown = dir
            .as_ref()
            .map(|d| crate::path_text::shorten_local(&d.to_string_lossy(), 6));
        let open = small_button(
            "moses-folder",
            t!("settings.moses.open_folder"),
            Box::new(cx.listener(move |_, _: &ClickEvent, _, cx| {
                if let Some(d) = &dir {
                    let _ = std::fs::create_dir_all(d);
                    cx.open_with_system(d);
                }
            })),
        );
        row(t!("settings.moses.folder_label"), shown, open)
    }

    /// Confere e salva; vazio tira o Moses.
    fn save_moses(&mut self, text: String, cx: &mut Context<Self>) {
        let text = text.trim().to_owned();
        let note = match MosesCommand::parse(&text) {
            Ok(_) => t!("settings.moses.saved", command = text),
            Err(MosesError::NotConfigured) => t!("settings.moses.cleared").to_owned(),
            Err(e) => {
                self.moses.note = Some(error_text(&e).into());
                return cx.notify();
            }
        };
        self.moses.field = None;
        self.moses.note = Some(note.into());
        self.live
            .update(cx, |l, cx| l.edit(|c| c.moses.command = text, cx));
        cx.notify();
    }

    /// Roda `<agente> --version` e mostra o que ele disse.
    /// Com o campo aberto, testa (e salva) o que está escrito nele.
    fn test_moses(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.moses.field.clone() {
            self.save_moses(text, cx);
            if self.moses.field.is_some() {
                return;
            }
        }
        let command = match MosesCommand::parse(&self.moses_command(cx)) {
            Ok(c) => c,
            Err(e) => {
                self.moses.note = Some(error_text(&e).into());
                return cx.notify();
            }
        };
        self.moses.note = Some(t!("settings.moses.testing").into());
        cx.notify();
        let words = command.version();
        let run = cx.background_spawn(async move {
            let (program, args) = words.split_first().unzip();
            std::process::Command::new(program.map_or("", String::as_str))
                .args(args.unwrap_or_default())
                .output()
        });
        cx.spawn(async move |this, cx| {
            let out = run.await;
            let note = match out {
                Ok(o) if o.status.success() => {
                    let said = String::from_utf8_lossy(&o.stdout);
                    t!("settings.moses.test_ok", version = said.trim())
                }
                Ok(o) => t!(
                    "settings.moses.test_failed",
                    error = String::from_utf8_lossy(&o.stderr).trim()
                ),
                Err(e) => t!("settings.moses.test_failed", error = e),
            };
            let _ = this.update(cx, |w, cx| {
                w.moses.note = Some(note.into());
                cx.notify();
            });
        })
        .detach();
    }

    /// Teclado com o campo do comando aberto (Enter salva, Esc desiste).
    /// Diz se a tecla era do campo.
    pub(super) fn moses_key(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let Some(field) = &mut self.moses.field else {
            return false;
        };
        match type_into(field, e, cx) {
            FieldKey::Ignored => return false,
            FieldKey::Typed => {}
            FieldKey::Cancel => self.moses.field = None,
            FieldKey::Save => {
                let text = field.clone();
                self.save_moses(text, cx);
            }
        }
        cx.stop_propagation();
        cx.notify();
        true
    }
}

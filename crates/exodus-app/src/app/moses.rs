//! O Moses na casca (DESIGN.md § Moses): a linha fixa da lateral, abaixo
//! da busca; a sessão própria dele no host local (`Moses`, fora da árvore),
//! com o agente num terminal na pasta dele e o app do perfil à direita; e o
//! estado vazio enquanto não há agente configurado.
//!
//! A conversa nova nasce digitando o comando no shell da aba (como a
//! retomada depois de reiniciar), com a primeira mensagem pedindo as
//! boas-vindas; voltar à aba não repete.

use exodus_core::moses::tune::{Tune, pretty};
use exodus_core::moses::{Home, MosesCommand};
use exodus_proto::shell_layout;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Styled,
    Window, div, prelude::FluentBuilder, px,
};
use serde_json::json;

use super::theme::{self, ACCENT, BORDER, GROUP_BG, HOVER, ROW_SELECTED, TEXT_DIM};
use super::{LOCAL_HOST, Root, TabKey};
use crate::moses::face;
use crate::press::Press as _;
use crate::settings::window::Page;
use crate::workspace::dock::{Anchor, App, Side};

/// O rótulo da sessão do Moses no Rex (não aparece na árvore da lateral).
pub(super) const SESSION: &str = "Moses"; // no-i18n: nome fixo da sessão

/// A sessão é a do Moses? Sem caixa: a lateral mostra o nome em minúsculas
/// e um rótulo `moses` não pode virar uma sessão solta na árvore.
pub(super) fn is_moses(label: &str) -> bool {
    label.trim().eq_ignore_ascii_case(SESSION)
}

/// A primeira mensagem: as boas-vindas e, se as rotinas rodaram desde a
/// última conversa, o resumo (ele conta ao dar as boas-vindas). Anota a
/// abertura de agora.
fn hello(home: &Home, name: &str) -> String {
    let recap = home.recap(home.opened());
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    if let Err(e) = home.mark_opened(now) {
        tracing::warn!(error = %e, "moses: abertura não anotou");
    }
    let mut out = t!("moses.hello", name = name);
    if recap.is_empty() {
        return out;
    }
    out.push(' ');
    out.push_str(&t!("moses.recap_ran", runs = recap.runs));
    if !recap.failed.is_empty() {
        out.push(' ');
        out.push_str(&t!("moses.recap_failed", names = recap.failed.join(", ")));
    }
    if recap.running > 0 {
        out.push(' ');
        out.push_str(&t!("moses.recap_running", n = recap.running));
    }
    out.push(' ');
    out.push_str(t!("moses.recap_tail"));
    out
}

/// O tamanho do rosto na linha da lateral.
const ROW_FACE: f32 = 28.0;

/// O estado do Moses na casca.
#[derive(Default)]
pub(super) struct MosesSlot {
    /// O estado vazio na tela (Moses sem configurar).
    pub(super) empty: bool,
    /// A linha a digitar quando a aba nova chegar.
    launch: Option<String>,
    /// Abrir assim que der (configurou com o estado vazio na tela).
    want_open: bool,
}

impl Root {
    /// A aba do Moses, se a sessão dele existe (a ativa, se é dela).
    pub(super) fn moses_tab(&self) -> Option<TabKey> {
        let host = self.ws.host(LOCAL_HOST)?;
        let session = host.sessions.iter().find(|s| is_moses(&s.label))?;
        if let Some(active) = self.active.as_ref().filter(|k| k.session == session.id) {
            return Some(active.clone());
        }
        let tab = session
            .tabs
            .iter()
            .find(|t| Some(&t.window) == session.active_window.as_ref())
            .or_else(|| session.tabs.first())?;
        Some(TabKey {
            host: LOCAL_HOST.to_owned(),
            session: session.id.clone(),
            window: tab.window.clone(),
        })
    }

    /// A aba na tela é do Moses (ou o estado vazio dele)?
    pub(super) fn moses_shown(&self) -> bool {
        if self.moses.empty {
            return true;
        }
        let Some(active) = &self.active else {
            return false;
        };
        self.ws
            .host(LOCAL_HOST)
            .and_then(|h| h.sessions.iter().find(|s| s.id == active.session))
            .is_some_and(|s| is_moses(&s.label) && active.host == LOCAL_HOST)
    }

    /// O clique na linha do Moses.
    pub(super) fn open_moses(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let command = self.config.moses.command.clone();
        let Ok(cmd) = MosesCommand::parse(&command) else {
            self.moses.empty = true;
            return cx.notify();
        };
        self.moses.empty = false;
        if let Some(key) = self.moses_tab() {
            self.activate(&key, window, cx);
            self.ensure_moses_app(window, cx);
            return;
        }
        let Some(home) = self.live.read(cx).store().paths().map(Home::new) else {
            return;
        };
        let name = self.config.moses.name().to_owned();
        let exodus = exodus_cli::moses::self_path();
        let setup = exodus_core::moses::Setup {
            exodus: Some(&exodus),
            agent: &self.config.moses,
        };
        if let Err(e) = home.prepare(&setup) {
            return tracing::warn!(error = %e, "moses: pasta não preparou");
        }
        let skip = self.config.moses.skip_permissions;
        let hello = hello(&home, &name);
        self.moses.launch = Some(format!("{}\n", cmd.interactive(skip, &hello)));
        let layout = shell_layout(Some(json!({ "cwd": home.dir().to_string_lossy() })));
        self.create_session_with(LOCAL_HOST, SESSION, layout, cx);
    }

    /// Põe o app do perfil à direita, se a aba ainda não tem.
    fn ensure_moses_app(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let has = self
            .active
            .as_ref()
            .and_then(|k| self.dock(k))
            .is_some_and(|d| d.has(App::Moses));
        if !has {
            self.open_app(App::Moses, Anchor::Root, Side::Right, window, cx);
            self.focus_terminal(window, cx);
        }
    }

    /// A cada quadro: digita a conversa nova quando a aba chega, e abre o
    /// Moses que acabou de ser configurado.
    pub(super) fn moses_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.moses.want_open) {
            self.open_moses(window, cx);
        }
        if self.moses.launch.is_none() {
            return;
        }
        let Some(key) = self.moses_tab().filter(|k| self.active.as_ref() == Some(k)) else {
            return;
        };
        let Some(block) = self.ws.tab(&key).and_then(|t| t.block.clone()) else {
            return;
        };
        let (Some(line), Some(control)) = (self.moses.launch.take(), self.control(LOCAL_HOST))
        else {
            return;
        };
        let fut = control.write(&key.session, &block, &line);
        cx.spawn(async move |_, _| {
            if let Err(e) = fut.await {
                tracing::warn!(error = %e, "moses: não digitou o comando");
            }
        })
        .detach();
        self.ensure_moses_app(window, cx);
    }

    /// O `[moses]` mudou: o perfil mostra o comando, o nome e a foto
    /// novos; com o estado vazio na tela e agora configurado, abre.
    pub(super) fn moses_config_changed(&mut self, cx: &mut Context<Self>) {
        let config = self.config.moses.clone();
        let configured = MosesCommand::parse(&config.command).is_ok();
        if let Some(view) = self.panel.view.clone() {
            view.update(cx, |p, cx| p.set_moses(config, cx));
        }
        cx.notify();
        if self.moses.empty && configured {
            self.moses.want_open = true;
            cx.notify();
        }
    }

    /// A linha fixa da lateral, abaixo da busca.
    pub(super) fn moses_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.moses_shown();
        let tab = self.moses_tab().and_then(|k| self.ws.tab(&k).cloned());
        let marks = tab
            .as_ref()
            .map(|t| super::rows::state_marks(t, self.ws.agent_now_ms()))
            .unwrap_or_default();
        let chevron = gpui::svg()
            .data(super::chrome::icon::CHEVRON_RIGHT)
            .flex_none()
            .size(px(14.0))
            .text_color(theme::color(TEXT_DIM));
        let text = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .truncate()
                    .child(self.config.moses.name().to_owned()),
            )
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(theme::color(TEXT_DIM))
                    .truncate()
                    .child(self.moses_subtitle()),
            );
        div()
            .id("moses-row")
            .mx(px(8.0))
            .mt(px(6.0))
            .mb(px(4.0))
            .min_h(px(46.0))
            .px(px(8.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(10.0))
            .rounded(px(theme::CARD_RADIUS))
            .border_1()
            .border_color(theme::color(BORDER))
            .bg(theme::color(GROUP_BG))
            .when(selected, |d| {
                d.bg(theme::color(ROW_SELECTED))
                    .text_color(theme::on_selected(theme::TEXT))
            })
            .when(!selected, |d| d.hover(|st| st.bg(theme::color(HOVER))))
            .on_press(cx.listener(|this, _, window, cx| this.open_moses(window, cx)))
            .child(face::avatar(
                ROW_FACE,
                self.config.moses.avatar().as_deref(),
            ))
            .child(text)
            .when(marks.is_empty(), |d| d.child(chevron))
            .children(marks)
            .into_any_element()
    }

    /// A linha apagada da linha do Moses: o agente e o modelo, ou o
    /// convite para configurar.
    fn moses_subtitle(&self) -> String {
        let command = &self.config.moses.command;
        let Ok(cmd) = MosesCommand::parse(command) else {
            return t!("moses.row_setup").to_owned();
        };
        let with = t!("moses.with", agent = cmd.launcher());
        match Tune::read(command).and_then(|t| t.model) {
            Some(model) => format!("{with} · {}", pretty(&model)),
            None => with,
        }
    }

    /// O estado vazio: o Moses ainda sem agente.
    pub(super) fn moses_empty(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.moses.empty {
            return None;
        }
        let button = div()
            .id("moses-setup")
            .mt(px(10.0))
            .h(px(40.0))
            .px(px(20.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .rounded(px(10.0))
            .bg(theme::color(ACCENT))
            .hover(|s| s.opacity(0.9))
            .text_size(px(14.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(gpui::white())
            .on_press(cx.listener(|this, _, window, cx| {
                this.open_settings_at(Page::Agent, window, cx);
            }))
            .child(t!("moses.setup", name = self.config.moses.name()))
            .child(
                gpui::svg()
                    .data(super::chrome::icon::ARROW_RIGHT)
                    .size(px(16.0))
                    .text_color(gpui::white()),
            );
        let body = div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(8.0))
            .p(px(32.0))
            .child(face::avatar(
                face::LARGE,
                self.config.moses.avatar().as_deref(),
            ))
            .child(
                div()
                    .pt(px(14.0))
                    .text_size(px(24.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t!("moses.empty_title", name = self.config.moses.name())),
            )
            .child(
                div()
                    .max_w(px(440.0))
                    .text_center()
                    .text_size(px(14.0))
                    .line_height(px(21.0))
                    .text_color(theme::color(TEXT_DIM))
                    .child(t!("moses.empty_text")),
            )
            .child(button);
        Some(body.into_any_element())
    }
}

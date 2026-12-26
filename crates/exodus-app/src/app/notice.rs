//! Aviso flutuante embaixo, no centro: título e uma linha de detalhe, some
//! sozinho em 20 s ou no `×`. Um aviso novo toma o lugar do anterior.
//!
//! - Painel que fechou sozinho (dono, 2026-12-23): quando o programa de um
//!   painel morre com erro, o Rex tira o bloco e o painel sumia sem dizer
//!   nada. O aviso diz qual painel fechou e com que código o programa
//!   saiu. `exit` normal (código 0) não avisa: foi a pessoa que pediu.
//! - Envio ao host remoto que falhou (dono, 2026-12-26): imagem colada ou
//!   arquivo solto que não chegou à máquina do terminal (ou pasta, que
//!   não vai).
//! - Porta aberta num terminal de host remoto (dono, 2026-12-26), com os
//!   botões "Abrir no navegador", "Só encaminhar" e "Ignorar"
//!   (`app/ports.rs`). Clicar num botão tira o aviso antes de agir: a
//!   ação pode pôr outro no lugar.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, Styled,
    Task, Window, div, px,
};

use super::Root;
use super::chrome;
use super::live::{PaneKey, TabView};
use super::theme::{self, ACCENT, TEXT, TEXT_DIM};
use crate::press::Press;
use crate::terminal_view::{UploadFailed, UploadFailure};

/// Quanto o aviso fica na tela.
const SHOWN: Duration = Duration::from_secs(20);

/// O que um botão do aviso faz.
type OnPress = Rc<dyn Fn(&mut Root, &mut Window, &mut Context<Root>)>;

/// Um botão do aviso (texto no destaque, como o "Reabrir").
#[derive(Clone)]
pub(super) struct NoticeButton {
    pub label: SharedString,
    pub on: OnPress,
}

impl NoticeButton {
    pub(super) fn new(
        label: impl Into<SharedString>,
        on: impl Fn(&mut Root, &mut Window, &mut Context<Root>) + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            on: Rc::new(on),
        }
    }
}

/// O aviso na tela.
pub(super) struct Notice {
    title: SharedString,
    hint: SharedString,
    buttons: Vec<NoticeButton>,
    _hide: Task<()>,
}

/// Painel que fechou sozinho: o programa saiu com erro. `None` para o
/// resto (fechado pela pessoa, `exit` com 0, ainda vivo).
pub(super) fn died(view: &TabView, cx: &gpui::App) -> Option<(SharedString, i32)> {
    let term = view.terminal()?.read(cx);
    let code = term.exit_code().filter(|c| *c != 0)?;
    Some((term.title().clone(), code))
}

impl Root {
    /// Mostra o aviso dos painéis em `gone` que fecharam sozinhos.
    pub(super) fn notice_exits(&mut self, gone: &[PaneKey], cx: &mut Context<Self>) {
        let dead: Vec<_> = gone
            .iter()
            .filter_map(|k| died(self.views.get(k)?, cx))
            .collect();
        let Some((name, code)) = dead.last().cloned() else {
            return;
        };
        for (name, code) in &dead {
            tracing::info!(%name, code, "painel fechou sozinho: o programa saiu");
        }
        let name = if name.is_empty() {
            t!("exit_notice.unnamed").into()
        } else {
            name
        };
        let title = match dead.len() {
            1 => t!("exit_notice.title", name = name),
            more => t!("exit_notice.title_many", count = more, name = name),
        };
        let hint = if code < 0 {
            t!("exit_notice.signal").to_owned()
        } else {
            t!("exit_notice.code", code = code)
        };
        self.show_notice(title, hint, cx);
    }

    /// Mostra o aviso de um envio ao host remoto que falhou.
    pub(super) fn notice_upload(&mut self, e: &UploadFailed, cx: &mut Context<Self>) {
        let title = match e.count {
            1 => t!("upload_notice.title", name = e.name),
            more => t!("upload_notice.title_many", count = more, name = e.name),
        };
        let hint = match &e.why {
            UploadFailure::Folder => t!("upload_notice.folder").to_owned(),
            UploadFailure::Unreadable => t!("upload_notice.unreadable").to_owned(),
            UploadFailure::Send(reason) => t!("upload_notice.send", reason = reason),
        };
        self.show_notice(title, hint, cx);
    }

    /// Põe o aviso na tela (no lugar do anterior) por [`SHOWN`].
    pub(super) fn show_notice(&mut self, title: String, hint: String, cx: &mut Context<Self>) {
        self.show_notice_with(title, hint, Vec::new(), cx);
    }

    /// [`Root::show_notice`] com botões.
    pub(super) fn show_notice_with(
        &mut self,
        title: String,
        hint: String,
        buttons: Vec<NoticeButton>,
        cx: &mut Context<Self>,
    ) {
        let hide = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SHOWN).await;
            this.update(cx, |r, cx| r.hide_notice(cx)).ok();
        });
        self.notice = Some(Notice {
            title: title.into(),
            hint: hint.into(),
            buttons,
            _hide: hide,
        });
        cx.notify();
    }

    /// Tira o aviso.
    pub(super) fn hide_notice(&mut self, cx: &mut Context<Self>) {
        if self.notice.take().is_some() {
            cx.notify();
        }
    }

    /// O aviso, flutuando embaixo e no centro (acima do de desfazer).
    pub(super) fn notice_toast(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let n = self.notice.as_ref()?;
        let (title, hint) = (n.title.clone(), n.hint.clone());
        let buttons: Vec<_> = n
            .buttons
            .iter()
            .enumerate()
            .map(|(i, b)| notice_button(i, b.clone(), cx))
            .collect();
        let close = chrome::small_svg_button("notice-close", chrome::icon::CLOSE)
            .on_press(cx.listener(|this, _, _, cx| this.hide_notice(cx)));
        let body = div()
            .flex()
            .flex_col()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::color(TEXT))
                    .child(title),
            )
            .child(div().text_color(theme::color(TEXT_DIM)).child(hint));
        let bubble = super::menu::float_panel()
            .id("notice-toast")
            .occlude()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(12.0))
            .px(px(14.0))
            .py(px(10.0))
            .rounded(px(12.0))
            .text_size(px(13.0))
            .child(body)
            .children(buttons)
            .child(close);
        let bottom = if self.undo.is_some() { 96.0 } else { 28.0 };
        Some(
            div()
                .absolute()
                .bottom(px(bottom))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(bubble),
        )
    }
}

/// Um botão do aviso: tira o aviso e faz o que ele diz.
fn notice_button(i: usize, b: NoticeButton, cx: &mut Context<Root>) -> impl IntoElement + use<> {
    let on = Rc::clone(&b.on);
    div()
        .id(("notice-button", i))
        .flex_none()
        .px(px(10.0))
        .py(px(4.0))
        .rounded(px(6.0))
        .text_color(theme::color(ACCENT))
        .font_weight(FontWeight::MEDIUM)
        .hover(|s| s.bg(theme::with_alpha(ACCENT >> 8, 0.14)))
        .on_press(cx.listener(move |this, _, window, cx| {
            this.hide_notice(cx);
            on(this, window, cx);
        }))
        .child(b.label)
}

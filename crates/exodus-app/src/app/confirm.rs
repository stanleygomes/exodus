//! Confirmação antes de destruir uma sessão (fechar a última aba com
//! `[tabs] close_last = "close-session"`) ou de fechar a janela com abas
//! de editor modificadas (Salvar tudo / Descartar / Cancelar, `quit`). O `session.destroy` vai com
//! `undoable` e o Rex guarda a sessão inteira (com tudo rodando) por cerca
//! de um minuto para o `client.undo_close`; mesmo assim, um atalho ou um
//! clique errado não pode matar uma sessão de dias sem perguntar.
//! Também antes de fechar um painel com agente ou programa rodando (o
//! shell parado fecha direto).
//! Enter confirma, Esc ou clique fora cancela.

use crate::motion::MotionExt as _;
use crate::press::Press;
use gpui::{
    Context, FocusHandle, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use super::Root;
use super::menu::float_panel;
use super::theme::{self, HOVER, TEXT_DIM};
use crate::workspace::{AgentState, Tab, TabKey};
use exodus_core::detect::{ForegroundProcess, is_shell};
use exodus_proto::BlockId;

/// Botão de destruir (vermelho; 4,8:1 com texto branco).
const DANGER: u32 = 0xdc26_26ff;

/// O que se confirma.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Ask {
    /// Destruir a sessão desta aba (a última dela).
    Destroy(TabKey),
    /// Fechar a sessão inteira pelo `×` do cabeçalho na lateral (a chave
    /// é uma aba dela, a ativa se for dela).
    CloseSession(TabKey),
    /// Fechar a janela com estas abas de editor modificadas.
    Quit(Vec<TabKey>),
    /// Fechar este painel, que tem agente ou programa rodando.
    ClosePane(TabKey, BlockId),
}

/// Pedido de confirmação aberto.
pub(super) struct Confirm {
    /// O que se confirma.
    pub ask: Ask,
    label: String,
    focus: FocusHandle,
    focused: bool,
}

/// Resposta de uma tecla no diálogo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Answer {
    /// Destrói a sessão (ou salva tudo e fecha).
    Yes,
    /// Fecha sem salvar (só no `Quit`).
    Discard,
    /// Cancela.
    No,
}

/// O que a tecla responde (repetição de tecla segurada não responde).
pub(super) fn answer(e: &KeyDownEvent) -> Option<Answer> {
    if e.is_held {
        return None;
    }
    match e.keystroke.key.as_str() {
        "enter" => Some(Answer::Yes),
        "escape" => Some(Answer::No),
        _ => None,
    }
}

impl Root {
    /// Pergunta antes de destruir a sessão da aba `key`.
    pub(super) fn ask_destroy(&mut self, key: TabKey, cx: &mut Context<Self>) {
        let label = self
            .ws
            .session(&key.host, &key.session)
            .map(|s| s.label.clone())
            .unwrap_or_default();
        self.open_confirm(Ask::Destroy(key), label, cx);
    }

    /// Abre o diálogo (some com o menu aberto).
    pub(super) fn open_confirm(&mut self, ask: Ask, label: String, cx: &mut Context<Self>) {
        self.menu = false;
        self.confirm = Some(Confirm {
            ask,
            label,
            focus: cx.focus_handle(),
            focused: false,
        });
        cx.notify();
    }

    /// Foca o diálogo no primeiro desenho depois de abrir.
    pub(super) fn focus_confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(c) = self.confirm.as_mut()
            && !c.focused
        {
            c.focused = true;
            window.focus(&c.focus, cx);
        }
    }

    fn answer_confirm(&mut self, a: Answer, window: &mut Window, cx: &mut Context<Self>) {
        let Some(c) = self.confirm.take() else { return };
        match c.ask {
            Ask::Destroy(key) | Ask::CloseSession(key) if a == Answer::Yes => {
                self.destroy_now(&key, cx);
            }
            Ask::Destroy(_) | Ask::CloseSession(_) => {}
            Ask::ClosePane(key, block) if a == Answer::Yes => {
                self.close_pane_now(key, block, cx);
            }
            Ask::ClosePane(..) => {}
            Ask::Quit(keys) => {
                if self.answer_quit(a, &keys, window, cx) {
                    return;
                }
            }
        }
        match self.active_view() {
            Some(view) => window.focus(&view.focus_handle(cx), cx),
            None => window.focus(&self.focus, cx),
        }
        cx.notify();
    }

    fn on_confirm_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        if let Some(a) = answer(e) {
            self.answer_confirm(a, window, cx);
        }
    }

    /// O diálogo.
    pub(super) fn confirm_panel(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let Some(c) = &self.confirm else {
            return div().into_any_element();
        };
        let panel = float_panel()
            .w(px(380.0))
            .p(px(16.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .text_size(px(13.0))
            .track_focus(&c.focus)
            .on_key_down(cx.listener(Self::on_confirm_key))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title(&c.ask, &c.label)),
            )
            .child(
                div()
                    .text_color(theme::color(TEXT_DIM))
                    .child(detail(&c.ask)),
            )
            .child(
                div()
                    .pt(px(6.0))
                    .flex()
                    .flex_row()
                    .justify_end()
                    .gap(px(8.0))
                    .children(buttons(&c.ask).into_iter().map(|(id, label, a, primary)| {
                        button(id, label, primary).on_press(cx.listener(
                            move |this, _, window, cx| this.answer_confirm(a, window, cx),
                        ))
                    })),
            );
        div()
            .id("confirm-backdrop")
            // O véu segura o mouse: nada atrás recebe o clique.
            .occlude()
            .absolute()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(self.corner))
            .bg(theme::color(scrim(theme::is_light())))
            // no-pointer: clicking outside the dialog only cancels it.
            .on_click(
                cx.listener(|this, _, window, cx| this.answer_confirm(Answer::No, window, cx)),
            )
            .child(
                div()
                    .id("confirm-panel")
                    // no-pointer: only keeps the click inside the dialog.
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(panel.sheet_in("confirm-pop")),
            )
            .fade_in("confirm-veil", crate::motion::POP)
            .into_any_element()
    }
}

/// Véu atrás do diálogo. No claro, 33% de preto já escurece bem; no
/// escuro o fundo é quase preto e 33% some (#16171b vira #0f0f12, o print
/// do QA não mostrava), então lá o véu é 60%: o texto do terminal e da
/// lateral apaga e o diálogo fica na frente.
pub(super) fn scrim(light: bool) -> u32 {
    if light { 0x0000_0055 } else { 0x0000_0099 }
}

fn title(ask: &Ask, label: &str) -> String {
    match ask {
        Ask::Destroy(_) | Ask::CloseSession(_) => t!("dialog.destroy_title", label = label),
        Ask::Quit(keys) => tp!("dialog.quit", keys.len()),
        Ask::ClosePane(..) => t!("dialog.close_pane_title", name = label),
    }
}

fn detail(ask: &Ask) -> &'static str {
    match ask {
        Ask::Destroy(_) => t!("dialog.destroy_detail"),
        Ask::CloseSession(_) => t!("dialog.close_session_detail"),
        Ask::Quit(_) => t!("dialog.quit_detail"),
        Ask::ClosePane(..) => t!("dialog.close_pane_detail"),
    }
}

/// Os botões do diálogo: id, texto, resposta e se é o principal.
fn buttons(ask: &Ask) -> Vec<(&'static str, &'static str, Answer, bool)> {
    match ask {
        Ask::Destroy(_) | Ask::CloseSession(_) => vec![
            ("confirm-no", t!("dialog.cancel"), Answer::No, false),
            ("confirm-yes", t!("dialog.close_session"), Answer::Yes, true),
        ],
        Ask::ClosePane(..) => vec![
            ("confirm-no", t!("dialog.cancel"), Answer::No, false),
            ("confirm-yes", t!("dialog.close_pane"), Answer::Yes, true),
        ],
        Ask::Quit(_) => vec![
            ("confirm-no", t!("dialog.cancel"), Answer::No, false),
            (
                "confirm-discard",
                t!("dialog.discard"),
                Answer::Discard,
                false,
            ),
            ("confirm-yes", t!("dialog.save_all"), Answer::Yes, true),
        ],
    }
}

/// O que roda no painel e pede confirmação para fechar: um agente
/// trabalhando ou esperando, ou qualquer programa que não seja o shell.
/// Processo desconhecido não pergunta.
pub(super) fn busy_name(pane: &Tab) -> Option<String> {
    busy(pane.agent, pane.process.as_ref()).then(|| pane.detection.title.clone())
}

fn busy(agent: Option<AgentState>, process: Option<&ForegroundProcess>) -> bool {
    matches!(agent, Some(AgentState::Working | AgentState::Blocked))
        || process.is_some_and(|p| !is_shell(p))
}

fn button(id: &'static str, label: &'static str, primary: bool) -> gpui::Stateful<gpui::Div> {
    let d = div()
        .id(id)
        .h(px(28.0))
        .px(px(12.0))
        .flex()
        .items_center()
        .rounded(px(6.0))
        .child(label);
    if primary {
        d.bg(theme::color(DANGER)).text_color(gpui::white())
    } else {
        d.hover(|s| s.bg(theme::color(HOVER)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn down(text: &'static str, is_held: bool) -> KeyDownEvent {
        KeyDownEvent {
            keystroke: gpui::Keystroke::parse(text).unwrap(),
            is_held,
            prefer_character_input: false,
        }
    }

    #[test]
    fn enter_confirma_esc_cancela_e_repeticao_nao_responde() {
        assert_eq!(answer(&down("enter", false)), Some(Answer::Yes));
        assert_eq!(answer(&down("escape", false)), Some(Answer::No));
        assert_eq!(answer(&down("enter", true)), None);
        assert_eq!(answer(&down("a", false)), None);
    }

    fn proc(name: &str) -> ForegroundProcess {
        ForegroundProcess {
            name: name.to_owned(),
            ..ForegroundProcess::default()
        }
    }

    #[test]
    fn so_pergunta_com_agente_ou_programa_rodando() {
        assert!(!busy(None, None), "processo desconhecido fecha direto");
        assert!(!busy(None, Some(&proc("zsh"))));
        assert!(!busy(None, Some(&proc("-bash"))), "shell de login");
        assert!(busy(None, Some(&proc("vim"))));
        assert!(busy(None, Some(&proc("claude"))));
        assert!(busy(Some(AgentState::Working), Some(&proc("zsh"))));
        assert!(busy(Some(AgentState::Blocked), None));
        assert!(!busy(Some(AgentState::Done), Some(&proc("zsh"))));
    }

    #[test]
    fn fechar_painel_oferece_cancelar_e_fechar() {
        let ask = Ask::ClosePane(
            TabKey {
                host: String::new(),
                session: exodus_proto::SessionId(String::new()),
                window: exodus_proto::WindowId(String::new()),
            },
            BlockId(String::new()),
        );
        let answers: Vec<Answer> = buttons(&ask).iter().map(|b| b.2).collect();
        assert_eq!(answers, [Answer::No, Answer::Yes]);
    }

    #[test]
    fn fechar_com_mudanca_oferece_salvar_descartar_e_cancelar() {
        let ask = Ask::Quit(Vec::new());
        let answers: Vec<Answer> = buttons(&ask).iter().map(|b| b.2).collect();
        assert_eq!(answers, [Answer::No, Answer::Discard, Answer::Yes]);
        let labels: Vec<&str> = buttons(&ask).iter().map(|b| b.1).collect();
        assert_eq!(
            labels,
            [
                t!("dialog.cancel"),
                t!("dialog.discard"),
                t!("dialog.save_all")
            ]
        );
    }
}

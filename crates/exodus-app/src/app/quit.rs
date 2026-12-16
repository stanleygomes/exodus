//! Fechar a janela (e com ela o app) sem perder edição: com alguma aba de
//! editor modificada (●), o × da barra, o fechar do sistema (Alt+F4, o
//! gerenciador de janelas) e o fim do app perguntam Salvar tudo /
//! Descartar / Cancelar (o diálogo de `confirm`). O GPUI não deixa
//! cancelar o `on_app_quit`; o app só termina quando a última janela
//! fecha, então vigiar o fechamento da janela cobre o quit.

use gpui::{Context, Window};

use super::Root;
use super::confirm::{Answer, Ask};
use crate::workspace::TabKey;

impl Root {
    /// Na abertura: o fechar do sistema passa por [`Root::may_close`].
    pub(super) fn guard_close(&mut self, window: &Window, cx: &mut Context<Self>) {
        let this = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            this.update(cx, |r, cx| r.may_close(window, cx))
                .unwrap_or(true)
        });
    }

    /// Pode fechar já? Com o cartão ou abas modificados, pergunta e diz não.
    fn may_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.ask_dirty_file_card(cx) {
            return false;
        }
        let dirty = self.editors.modified(cx);
        if dirty.is_empty() {
            self.persist_editors(cx);
            return true;
        }
        if let Some(first) = dirty.first() {
            self.activate(&first.clone(), window, cx);
        }
        self.open_confirm(Ask::Quit(dirty), String::new(), cx);
        false
    }

    /// O × da barra de título.
    pub(crate) fn request_close_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.may_close(window, cx) {
            window.remove_window();
        }
    }

    /// Resposta do diálogo de fechar. `true` = a janela fechou.
    pub(super) fn answer_quit(
        &mut self,
        a: Answer,
        keys: &[TabKey],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        match a {
            Answer::No => false,
            Answer::Discard => {
                self.persist_editors(cx);
                window.remove_window();
                true
            }
            Answer::Yes => match self.editors.save_all(keys, cx) {
                None => {
                    self.persist_editors(cx);
                    window.remove_window();
                    true
                }
                // Não gravou (conflito, erro): mostra a aba com o aviso.
                Some(key) => {
                    self.activate(&key, window, cx);
                    false
                }
            },
        }
    }
}

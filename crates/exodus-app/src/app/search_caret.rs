//! O cursor da busca global pisca (dono, 2026-12-28: parado, parecia que
//! o app tinha travado). O campo é texto desenhado, não um editor, então
//! o pisca é daqui: a mesma regra do terminal e do editor
//! ([`crate::blink::Phase`], `cursor_blink` do config), com um timer só
//! enquanto a busca está aberta. Digitar acende de novo.

use std::time::Instant;

use gpui::{Context, Task};

use super::Root;
use crate::blink::Phase;
use crate::settings::live::ActiveLook;

impl Root {
    /// Liga o timer do pisca da busca recém-aberta: cada troca de fase
    /// redesenha; para sozinho quando a busca fecha.
    pub(super) fn start_search_blink(cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            loop {
                let wait = this.update(cx, |r, _| {
                    r.search
                        .as_ref()
                        .map(|s| s.caret.until_toggle(Instant::now()))
                });
                let Ok(Some(wait)) = wait else { return };
                cx.background_executor().timer(wait).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    return;
                }
            }
        })
    }

    /// O cursor da busca aparece agora? Sem pisca no config, sempre.
    pub(super) fn search_caret_lit(&self, cx: &gpui::App) -> bool {
        let blink = cx.try_global::<ActiveLook>().is_some_and(|l| l.0.blink);
        !blink
            || self
                .search
                .as_ref()
                .is_none_or(|s| s.caret.lit(Instant::now()))
    }

    /// Digitou ou apagou: o cursor acende de novo.
    pub(super) fn restart_search_caret(&mut self) {
        if let Some(s) = self.search.as_mut() {
            s.caret = Phase::new(Instant::now());
        }
    }
}

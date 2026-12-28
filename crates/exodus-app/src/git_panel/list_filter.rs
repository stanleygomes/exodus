//! A busca da lista de mudanças (dono, 2026-12-28): a mesma pílula da
//! aba Arquivos, acima dos grupos; filtra pelo caminho, sem diferenciar
//! maiúscula. Esc limpa; ↓ entra na lista.

use gpui::{
    Context, Entity, Focusable, InteractiveElement, IntoElement, ParentElement, Styled, div, px,
};

use super::ui::{self, icon};
use super::view::GitView;
use crate::app::chrome::search_pill;
use crate::press::Press;
use crate::text_edit::{EditorEvent, TextEditor};

/// Altura da pílula (a da aba Arquivos).
const PILL_H: f32 = 28.0;

/// O caminho passa no filtro? (Vazio: tudo passa.)
#[must_use]
pub fn matches(path: &str, query: &str) -> bool {
    let q = query.trim();
    q.is_empty() || path.to_lowercase().contains(&q.to_lowercase())
}

impl GitView {
    /// O campo mudou.
    pub(super) fn on_filter(
        &mut self,
        field: Entity<TextEditor>,
        e: &EditorEvent,
        cx: &mut Context<Self>,
    ) {
        match e {
            EditorEvent::Changed => self.list.query = field.read(cx).text(),
            EditorEvent::Escape => {
                field.update(cx, |f, cx| f.reset("", cx));
                self.list.query.clear();
            }
            EditorEvent::Submit => {}
        }
        cx.notify();
    }

    /// A pílula de busca.
    pub(super) fn filter_view(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (svg, tip) = if self.list.tree {
            (icon::FLAT, t!("git.view_list"))
        } else {
            (icon::TREE, t!("git.view_tree"))
        };
        let toggle = ui::icon_button("git-tree-toggle", svg, tip)
            .on_press(cx.listener(|v, _, _, cx| v.toggle_tree(cx)));
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(4.0))
            .px(px(8.0))
            .pt(px(8.0))
            .pb(px(2.0))
            .child(
                search_pill(PILL_H)
                    .flex_1()
                    .min_w_0()
                    .capture_key_down(cx.listener(|v, e: &gpui::KeyDownEvent, window, cx| {
                        if e.keystroke.key == "down" {
                            cx.stop_propagation();
                            v.list.cursor = None;
                            window.focus(&v.list.focus, cx);
                            v.on_list_key(e, window, cx);
                        }
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h(px(18.0))
                            .child(self.list.filter.clone()),
                    ),
            )
            .child(toggle)
    }

    /// Foca a busca (↑ no topo da lista).
    pub(super) fn focus_filter(&self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let handle = self.list.filter.focus_handle(cx);
        window.focus(&handle, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filtro_pelo_caminho() {
        assert!(matches("src/Lib.rs", "lib"));
        assert!(matches("src/lib.rs", "  "));
        assert!(matches("src/lib.rs", "SRC/"));
        assert!(!matches("README.md", "lib"));
    }
}

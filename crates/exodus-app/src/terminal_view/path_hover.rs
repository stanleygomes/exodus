//! Caminhos de arquivo na tela do terminal (M12): com Ctrl segurado, o
//! caminho sob o mouse ganha sublinhado; Ctrl+clique abre no editor do
//! Exodus; clique direito num caminho abre o menu (editor do Exodus,
//! `$EDITOR` numa aba nova, pasta). Quem resolve o caminho contra a pasta
//! da aba e age é a casca ([`PathEvent`]).

use std::ops::Range;

use gpui::{
    AnyElement, Context, EventEmitter, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, ParentElement, Pixels, Point, SharedString, Styled, anchored, deferred, div,
    px,
};

use super::TerminalView;
use crate::app::theme::{self, FLOAT_BORDER, FLOAT_TINT, HOVER, TEXT};
use crate::editor::path_link::{self, PathHit};

/// O que fazer com o caminho clicado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathEvent {
    /// Abrir no editor do Exodus.
    Open(PathHit),
    /// Abrir no `$EDITOR` numa aba nova do terminal, na pasta certa.
    External(PathHit),
    /// Abrir a pasta que contém o arquivo.
    Folder(PathHit),
}

impl EventEmitter<PathEvent> for TerminalView {}

/// Estado do sublinhado e do menu.
#[derive(Debug, Default)]
pub(super) struct PathHover {
    /// Linha da tela e colunas sublinhadas.
    pub underline: Option<(u16, Range<usize>)>,
    menu: Option<(Point<Pixels>, PathHit)>,
}

impl TerminalView {
    fn path_at(&self, p: Point<Pixels>) -> Option<(u16, PathHit)> {
        let at = self.cell_at(p)?;
        let row = self.row_chars(at.row);
        path_link::find_at(&row, usize::from(at.col)).map(|h| (at.row, h))
    }

    /// Mouse andou (ou Ctrl mudou): liga/desliga o sublinhado.
    pub(super) fn hover_path(&mut self, p: Point<Pixels>, ctrl: bool, cx: &mut Context<Self>) {
        let now = if ctrl {
            self.path_at(p).map(|(row, h)| (row, h.cols))
        } else {
            None
        };
        if now != self.paths.underline {
            self.paths.underline = now;
            cx.notify();
        }
    }

    /// Ctrl solto: some o sublinhado.
    pub(super) fn ctrl_released(&mut self, cx: &mut Context<Self>) {
        if self.paths.underline.take().is_some() {
            cx.notify();
        }
    }

    /// Ctrl+clique num caminho: abre no editor. `true` = tratou.
    pub(super) fn ctrl_click(&mut self, e: &MouseDownEvent, cx: &mut Context<Self>) -> bool {
        if !e.modifiers.control || e.modifiers.shift {
            return false;
        }
        let Some((_, hit)) = self.path_at(e.position) else {
            return false;
        };
        cx.emit(PathEvent::Open(hit));
        true
    }

    /// Clique direito num caminho: abre o menu. `true` = tratou.
    pub(super) fn path_menu_at(&mut self, e: &MouseDownEvent, cx: &mut Context<Self>) -> bool {
        let Some((_, hit)) = self.path_at(e.position) else {
            return false;
        };
        self.paths.menu = Some((e.position, hit));
        cx.notify();
        true
    }

    /// O menu do caminho, se aberto.
    pub(super) fn path_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (at, hit) = self.paths.menu.clone()?;
        let item = |id: &'static str, label: &'static str, ev: PathEvent| {
            div()
                .id(id)
                .px(px(10.0))
                .py(px(5.0))
                .rounded(px(6.0))
                .hover(|s| s.bg(theme::color(HOVER)))
                .child(label)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |v, _, _, cx| {
                        cx.stop_propagation();
                        v.paths.menu = None;
                        cx.emit(ev.clone());
                        cx.notify();
                    }),
                )
        };
        let title: SharedString = hit.path.clone().into();
        let panel = div()
            .id("path-menu")
            .w(px(260.0))
            .p(px(6.0))
            .rounded(px(10.0))
            .bg(theme::with_alpha(FLOAT_TINT, 0.97))
            .border_1()
            .border_color(theme::color(FLOAT_BORDER))
            .text_size(px(12.5))
            .text_color(theme::color(TEXT))
            .font_family(theme::UI_FONT)
            .child(
                div()
                    .px(px(10.0))
                    .py(px(4.0))
                    .truncate()
                    .opacity(0.6)
                    .child(title),
            )
            .child(item(
                "path-open",
                "Abrir no editor do Exodus",
                PathEvent::Open(hit.clone()),
            ))
            .child(item(
                "path-ext",
                "Abrir no $EDITOR (aba nova)",
                PathEvent::External(hit.clone()),
            ))
            .child(item("path-dir", "Abrir a pasta", PathEvent::Folder(hit)))
            .on_mouse_down_out(cx.listener(|v, _, _, cx| {
                v.paths.menu = None;
                cx.notify();
            }));
        Some(deferred(anchored().position(at).child(panel)).into_any_element())
    }
}

/// `$EDITOR` abrindo o arquivo na linha: o texto digitado na aba nova.
/// Caminho entre aspas simples (sem expansão do shell).
#[must_use]
pub fn editor_command(path: &str, line: Option<u32>) -> String {
    let quoted = format!("'{}'", path.replace('\'', r"'\''"));
    match line {
        Some(l) => format!("\"${{EDITOR:-vi}}\" +{l} {quoted}\n"),
        None => format!("\"${{EDITOR:-vi}}\" {quoted}\n"),
    }
}

#[cfg(test)]
mod tests {
    use super::editor_command;

    #[test]
    fn comando_do_editor_externo_protege_o_caminho() {
        assert_eq!(
            editor_command("a.rs", Some(3)),
            "\"${EDITOR:-vi}\" +3 'a.rs'\n"
        );
        assert_eq!(
            editor_command("it's $x.rs", None),
            "\"${EDITOR:-vi}\" 'it'\\''s $x.rs'\n"
        );
    }
}

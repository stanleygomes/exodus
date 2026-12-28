//! O cabeçalho da aba de editor (dono, 2026-12-28, no jeito do macOS): o
//! caminho como a barra do Finder (cada pasta clicável) e os botões de
//! ícone com dica (quebra de linha, ver mudanças, comparar com a área de
//! transferência, formatar e salvar). O ● de mudança fica no título do
//! cartão ou da aba.

use crate::press::Press as _;
use std::sync::Arc;

use std::path::{Path, PathBuf};

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};

use super::compare::CompareWith;
use super::lang::Lang;
use super::tab::{Body, EditorTab, Notice, TabEvent};
use crate::app::chrome::{self, icon};
use crate::app::theme::color as ui_color;
use crate::app::theme::{BORDER, HOVER, TEXT, TEXT_DIM};

/// Quantas pastas o caminho mostra antes do nome (as de cima viram "…").
const MAX_CRUMBS: usize = 4;

/// Uma parte do caminho: o texto e, nas pastas, a pasta (clicável).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Crumb {
    /// O que aparece.
    pub label: String,
    /// A pasta (o nome do arquivo não tem).
    pub dir: Option<PathBuf>,
}

/// As partes do caminho de `path`: a casa vira `~`, só as `max` últimas
/// pastas aparecem (antes delas, "…", que também é clicável) e o nome do
/// arquivo por último.
#[must_use]
pub fn crumbs(path: &Path, home: Option<&Path>, max: usize) -> Vec<Crumb> {
    let mut dirs: Vec<Crumb> = Vec::new();
    let mut at = path.parent();
    while let Some(dir) = at {
        let label = if Some(dir) == home {
            "~".to_owned() // no-i18n: casa
        } else {
            match dir.file_name() {
                Some(n) => n.to_string_lossy().into_owned(),
                None => "/".to_owned(), // no-i18n: raiz
            }
        };
        let stop = Some(dir) == home;
        dirs.push(Crumb {
            label,
            dir: Some(dir.to_path_buf()),
        });
        if stop {
            break;
        }
        at = dir.parent();
    }
    dirs.reverse();
    if dirs.len() > max {
        let cut = dirs.len() - max;
        let more = Crumb {
            label: "…".to_owned(), // no-i18n: reticências
            dir: dirs[cut - 1].dir.clone(),
        };
        dirs.drain(..cut);
        dirs.insert(0, more);
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
    dirs.push(Crumb {
        label: name.unwrap_or_default(),
        dir: None,
    });
    dirs
}

fn tip(text: &'static str) -> impl Fn(&mut Window, &mut gpui::App) -> gpui::AnyView + 'static {
    crate::app::history_tip::text(text)
}

/// Botão de ícone da barra do editor (24 px), com dica.
fn icon_button(
    id: &'static str,
    svg: &'static [u8],
    hint: &'static str,
) -> gpui::Stateful<gpui::Div> {
    chrome::svg_icon_button(id, svg, 24.0, 14.0).tooltip(tip(hint))
}

impl EditorTab {
    /// Cabeçalho: o caminho (cada pasta clicável, como a barra do Finder)
    /// e os botões de ícone. A posição do cursor e a linguagem ficam na
    /// barra de status, embaixo.
    pub(super) fn header(&self, cx: &mut Context<Self>) -> AnyElement {
        let ready = matches!(self.body, Body::Ready(_));
        div()
            .flex_none()
            .h(px(30.0))
            .flex()
            .items_center()
            .gap(px(2.0))
            .pl(px(10.0))
            .pr(px(6.0))
            .border_b_1()
            .border_color(ui_color(BORDER))
            .child(self.crumbs(cx))
            .when(ready, |d| {
                d.when(self.lang == Some(Lang::Markdown), |d| {
                    d.child(self.markdown_button(cx))
                })
                .child(self.wrap_button(cx))
                .child(
                    icon_button("ed-diff", icon::DIFF, t!("editor.view_changes"))
                        .on_press(cx.listener(|t, _, w, cx| t.toggle_diff(w, cx))),
                )
                .child(
                    icon_button("ed-compare", icon::COMPARE, t!("editor.compare_clipboard"))
                        .on_press(cx.listener(|t, _, w, cx| t.compare_clipboard(w, cx))),
                )
                .when(self.can_format(), |d| d.child(self.format_button(cx)))
                .child(
                    icon_button("ed-save", icon::SAVE, t!("editor.save"))
                        .on_press(cx.listener(|t, _, w, cx| t.save(false, w, cx))),
                )
            })
            .into_any_element()
    }

    /// As pastas do arquivo e o nome; clicar numa pasta pede para
    /// mostrá-la (na aba Arquivos ou no gerenciador).
    fn crumbs(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let parts = crumbs(&self.path, home.as_deref(), MAX_CRUMBS);
        let n = parts.len();
        let items = parts.into_iter().enumerate().flat_map(move |(i, c)| {
            let sep = (i > 0).then(|| div().flex_none().opacity(0.6).child("›").into_any_element()); // no-i18n: glifo
            let label = div()
                .id(("ed-crumb", i))
                .min_w_0()
                // As pastas de cima encolhem antes (peso maior), como na
                // barra do Finder: a mais perto do arquivo é a última a
                // virar "…".
                .flex_shrink(((n - i) * (n - i)) as f32)
                .px(px(3.0))
                .rounded(px(4.0))
                .truncate()
                .child(SharedString::from(c.label));
            let item = match c.dir {
                Some(dir) => label
                    .cursor_pointer()
                    .hover(|s| s.bg(ui_color(HOVER)).text_color(ui_color(TEXT)))
                    .on_press(
                        cx.listener(move |_, _, _, cx| cx.emit(TabEvent::Reveal(dir.clone()))),
                    )
                    .into_any_element(),
                None => label
                    .flex_shrink_0()
                    .text_color(ui_color(TEXT))
                    .into_any_element(),
            };
            sep.into_iter().chain(std::iter::once(item))
        });
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(2.0))
            .overflow_hidden()
            .text_size(px(12.0))
            .text_color(ui_color(TEXT_DIM))
            .children(items)
    }

    /// Mostra e esconde a prévia do Markdown.
    fn markdown_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        chrome::toggle_icon_button("ed-md", icon::PREVIEW, self.md.on)
            .tooltip(tip(t!("action.editor.markdown_preview")))
            .on_press(cx.listener(|t, _, w, cx| t.toggle_markdown(w, cx)))
    }

    /// Liga e desliga a quebra de linha.
    fn wrap_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let wrap = self.editor().is_some_and(|e| e.read(cx).wraps());
        chrome::toggle_icon_button("ed-wrap", icon::WRAP, wrap)
            .tooltip(tip(t!("editor.wrap")))
            .on_press(cx.listener(|t, _, _, cx| {
                if let Some(ed) = t.editor() {
                    ed.update(cx, |e, cx| e.set_wrap(!e.wraps(), cx));
                }
            }))
    }

    /// "Formatar" (Shift+clique compacta).
    fn format_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        icon_button("ed-format", icon::FORMAT, t!("editor.format.tip")).on_press(cx.listener(
            |t, e: &gpui::ClickEvent, w, cx| {
                t.format_doc(e.modifiers().shift, w, cx);
            },
        ))
    }

    /// Compara o texto do editor com o que está na área de transferência.
    fn compare_clipboard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = cx
            .read_from_clipboard()
            .and_then(|c| c.text())
            .filter(|t| !t.is_empty());
        let Some(text) = text else {
            self.notice = Some(Notice::Info(t!("editor.diff.clipboard_empty").into()));
            cx.notify();
            return;
        };
        self.compare_with(CompareWith::Text(Arc::from(text)), window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(p: &str, home: Option<&str>, max: usize) -> Vec<String> {
        crumbs(Path::new(p), home.map(Path::new), max)
            .into_iter()
            .map(|c| c.label)
            .collect()
    }

    #[test]
    fn caminho_com_casa_corte_e_nome() {
        assert_eq!(
            labels("/home/u/projects/a/b.rs", Some("/home/u"), 4),
            ["~", "projects", "a", "b.rs"]
        );
        assert_eq!(
            labels("/home/u/p/q/r/s/t.rs", Some("/home/u"), 3),
            ["…", "q", "r", "s", "t.rs"]
        );
        assert_eq!(labels("/etc/x.conf", None, 4), ["/", "etc", "x.conf"]);
        let c = crumbs(
            Path::new("/home/u/p/q/r/s/t.rs"),
            Some(Path::new("/home/u")),
            3,
        );
        assert_eq!(c[0].dir.as_deref(), Some(Path::new("/home/u/p")));
        assert_eq!(c.last().and_then(|c| c.dir.clone()), None);
    }
}

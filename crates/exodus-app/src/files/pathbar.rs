//! A barra de caminho no rodapé da aba Arquivos, como a do Finder: a
//! pasta da árvore › … › a linha do cursor (ou o arquivo aberto). Clicar
//! numa parte leva o cursor até ela.

use std::path::{Path, PathBuf};

use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, div, px,
};

use super::FilesView;
use crate::app::theme::{self, BORDER, HOVER, TEXT, TEXT_DIM};
use crate::press::Press;

/// As partes do caminho de `root` até `path`: nome e caminho completo de
/// cada uma, a raiz primeiro. Fora da raiz, só a raiz.
#[must_use]
pub fn crumbs(root: &Path, path: Option<&Path>) -> Vec<(String, PathBuf)> {
    let name = |p: &Path| {
        p.file_name()
            .map_or_else(|| p.to_string_lossy(), |n| n.to_string_lossy())
            .into_owned()
    };
    let mut out = vec![(name(root), root.to_path_buf())];
    let Some(rel) = path.and_then(|p| p.strip_prefix(root).ok()) else {
        return out;
    };
    let mut at = root.to_path_buf();
    for part in rel.components() {
        at.push(part);
        out.push((name(&at), at.clone()));
    }
    out
}

impl FilesView {
    /// O rodapé com o caminho, se há pasta.
    pub(super) fn path_bar(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let root = self.tree.as_ref()?.root().to_path_buf();
        let shown = self.cursor.as_ref().or(self.selected.as_ref());
        let parts = crumbs(&root, shown.map(PathBuf::as_path));
        let last = parts.len() - 1;
        let items = parts.into_iter().enumerate().flat_map(|(i, (name, path))| {
            let sep = (i > 0).then(|| {
                div()
                    .flex_none()
                    .text_color(theme::color(TEXT_DIM))
                    .child(SharedString::from("›")) // no-i18n: glifo
                    .into_any_element()
            });
            let crumb = div()
                .id(("files-crumb", i))
                .min_w_0()
                .when_last(i == last)
                .px(px(4.0))
                .rounded(px(4.0))
                .truncate()
                .cursor_pointer()
                .hover(|s| s.bg(theme::color(HOVER)))
                .on_press(cx.listener(move |v, _, _, cx| v.go_to(&path, cx)))
                .child(SharedString::from(name))
                .into_any_element();
            sep.into_iter().chain(std::iter::once(crumb))
        });
        Some(
            div()
                .flex_none()
                .h(px(26.0))
                .px(px(8.0))
                .flex()
                .items_center()
                .gap(px(2.0))
                .overflow_hidden()
                .border_t_1()
                .border_color(theme::color(BORDER))
                .text_size(px(11.5))
                .text_color(theme::color(TEXT_DIM))
                .children(items),
        )
    }

    /// Mostra `path` na árvore (o caminho do editor clicado). Fora da
    /// pasta da árvore, `false`.
    pub fn reveal_path(&mut self, path: &Path, cx: &mut Context<Self>) -> bool {
        if !self
            .tree
            .as_ref()
            .is_some_and(|t| path.starts_with(t.root()))
        {
            return false;
        }
        self.go_to(path, cx);
        true
    }

    /// Leva o cursor até `path` (abre as pastas até ele).
    fn go_to(&mut self, path: &Path, cx: &mut Context<Self>) {
        let is_root = self.tree.as_ref().is_some_and(|t| t.root() == path);
        if let Some(tree) = &mut self.tree
            && tree.reveal(path)
        {
            self.rewatch(cx);
        }
        if is_root {
            self.cursor = None;
            self.scroll.scroll_to_item(0, gpui::ScrollStrategy::Top);
        } else {
            let spots = self.spots();
            self.move_cursor(path.to_path_buf(), &spots, cx);
        }
        cx.notify();
    }
}

/// A última parte (a linha em si) no texto normal; as pastas de cima,
/// apagadas.
trait LastCrumb {
    fn when_last(self, last: bool) -> Self;
}

impl<E: Styled> LastCrumb for E {
    fn when_last(self, last: bool) -> Self {
        if last {
            self.text_color(theme::color(TEXT)).flex_shrink_0()
        } else {
            self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partes_da_raiz_ate_a_linha() {
        let root = Path::new("/r/proj");
        let names = |p: Option<&str>| -> Vec<String> {
            crumbs(root, p.map(Path::new))
                .into_iter()
                .map(|c| c.0)
                .collect()
        };
        assert_eq!(names(None), ["proj"]);
        assert_eq!(
            names(Some("/r/proj/src/main.rs")),
            ["proj", "src", "main.rs"]
        );
        assert_eq!(names(Some("/fora/x")), ["proj"]);
        let full = crumbs(root, Some(Path::new("/r/proj/src/main.rs")));
        assert_eq!(full[1].1, Path::new("/r/proj/src"));
    }
}

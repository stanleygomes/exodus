//! Imagem aberta no cartão do editor (dono, 2026-12-28), como a prévia do
//! macOS: a imagem inteira, reduzida para caber e nunca esticada, sobre o
//! fundo do cartão. Formato que o GPUI não lê cai num aviso.

use std::path::Path;

use gpui::{IntoElement, ObjectFit, ParentElement, Styled, StyledImage, div, img, px};

use crate::app::theme::{self, TEXT_DIM};

/// Extensões que o GPUI desenha.
const VIEWABLE: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "ico", "tif", "tiff",
];

/// `path` é uma imagem que o cartão sabe mostrar?
#[must_use]
pub fn is_viewable_image(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| VIEWABLE.contains(&e.to_ascii_lowercase().as_str()))
}

/// O corpo da aba com a imagem.
pub(super) fn image_body(path: &Path) -> gpui::AnyElement {
    div()
        .flex_1()
        .min_h_0()
        .p(px(16.0))
        .flex()
        .items_center()
        .justify_center()
        .child(
            img(path.to_path_buf())
                .size_full()
                .object_fit(ObjectFit::ScaleDown)
                .with_fallback(|| {
                    div()
                        .text_size(px(13.0))
                        .text_color(theme::color(TEXT_DIM))
                        .child(t!("editor.image_failed"))
                        .into_any_element()
                }),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn so_formatos_que_o_gpui_le() {
        assert!(is_viewable_image(Path::new("a/Logo.PNG")));
        assert!(is_viewable_image(Path::new("x.svg")));
        assert!(!is_viewable_image(Path::new("img.cr3")));
        assert!(!is_viewable_image(Path::new("a.txt")));
    }
}

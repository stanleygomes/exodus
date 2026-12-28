//! Espaço pré-visualiza a linha do cursor, como o Quick Look do Finder:
//! imagem aparece por cima da lista; texto abre no cartão (que já é a
//! prévia de texto); o resto mostra nome, tamanho e tipo. Com a prévia
//! aberta, ↑/↓ trocam de arquivo e ela acompanha; Espaço ou Esc fecham.

use std::path::{Path, PathBuf};

use gpui::{
    Context, InteractiveElement, IntoElement, ObjectFit, ParentElement, SharedString, Styled,
    StyledImage, div, img, px,
};

use super::FilesView;
use super::columns::{Meta, kind_text, size_text};
use super::kind::{self, Kind};
use crate::app::theme::{self, TEXT, TEXT_DIM};

/// O que a prévia de `path` mostra.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// A imagem.
    Image,
    /// Abre no cartão (texto).
    Card,
    /// Nome, tamanho e tipo.
    Info,
    /// Pasta: nada a mostrar.
    Nothing,
}

/// A prévia que cabe a `path`.
#[must_use]
pub fn look_of(path: &Path, dir: bool) -> Look {
    if dir {
        return Look::Nothing;
    }
    match kind::of(path, false) {
        Kind::Image => Look::Image,
        _ if crate::editor::file::looks_binary(path) => Look::Info,
        _ => Look::Card,
    }
}

impl FilesView {
    /// Espaço: abre ou fecha a prévia do cursor. `true` = tratou.
    pub(super) fn toggle_preview(&mut self, cx: &mut Context<Self>) -> bool {
        if self.preview.take().is_some() {
            cx.notify();
            return true;
        }
        let Some(path) = self.cursor.clone() else {
            return false;
        };
        self.show_preview(path, cx)
    }

    /// Mostra a prévia de `path` (texto vai para o cartão).
    pub(super) fn show_preview(&mut self, path: PathBuf, cx: &mut Context<Self>) -> bool {
        match look_of(&path, path.is_dir()) {
            Look::Nothing => {
                self.preview = None;
                return false;
            }
            Look::Card => {
                self.preview = None;
                self.selected = Some(path.clone());
                cx.emit(super::FilesEvent::Open(path));
            }
            Look::Image | Look::Info => self.preview = Some(path),
        }
        cx.notify();
        true
    }

    /// A prévia por cima da lista, se aberta.
    pub(super) fn preview_view(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let path = self.preview.clone()?;
        let name: SharedString = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
            .into();
        let body = if look_of(&path, false) == Look::Image {
            let fallback = path.clone();
            img(path.clone())
                .size_full()
                .object_fit(ObjectFit::Contain)
                // Não abriu (corrompido, formato que o GPUI não lê): os dados.
                .with_fallback(move || info(&fallback).into_any_element())
                .into_any_element()
        } else {
            info(&path).into_any_element()
        };
        Some(
            div()
                .id("files-preview")
                .absolute()
                .inset_0()
                .p(px(12.0))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .bg(theme::solid(theme::CARD_BG))
                // no-pointer: clicar na prévia só fecha.
                .on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(|v, _, _, cx| {
                        v.preview = None;
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .flex_none()
                        .truncate()
                        .text_size(px(12.5))
                        .text_color(theme::color(TEXT))
                        .child(name),
                )
                .child(div().flex_1().min_h_0().child(body)),
        )
    }
}

/// Nome, tamanho e tipo de um arquivo que não tem prévia.
fn info(path: &Path) -> impl IntoElement {
    let meta = Meta::of(path);
    let size = meta.size.map(size_text).unwrap_or_default();
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(4.0))
        .text_size(px(12.5))
        .text_color(theme::color(TEXT_DIM))
        .child(SharedString::from(kind_text(path, false)))
        .child(SharedString::from(size))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imagem_texto_binario_e_pasta() {
        let d = tempfile::tempdir().unwrap();
        let txt = d.path().join("a.md");
        std::fs::write(&txt, "# oi\n").unwrap();
        let bin = d.path().join("a.bin");
        std::fs::write(&bin, [0u8, 1, 2]).unwrap();
        assert_eq!(look_of(&d.path().join("x.png"), false), Look::Image);
        assert_eq!(look_of(&txt, false), Look::Card);
        assert_eq!(look_of(&bin, false), Look::Info);
        assert_eq!(look_of(d.path(), true), Look::Nothing);
    }
}

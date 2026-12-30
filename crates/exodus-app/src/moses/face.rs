//! O rosto do agente: a foto que o dono escolheu ou, sem ela, o do Sinai
//! (as tábuas da lei com um rosto, em branco sobre a cor de destaque).

use std::path::Path;
use std::sync::Arc;

use gpui::{
    Div, ImageSource, IntoElement as _, ObjectFit, ParentElement as _, Styled as _,
    StyledImage as _, div, img, px, svg,
};

use crate::app::theme::{self, ACCENT};

/// Na linha da lateral.
pub const SMALL: f32 = 22.0;
/// No alto do painel.
pub const MEDIUM: f32 = 72.0;
/// No estado vazio.
pub const LARGE: f32 = 128.0;

/// Quanto do círculo o desenho ocupa.
const FILL: f32 = 0.74;
const FACE: &[u8] = include_bytes!("../../assets/moses.svg");

/// O avatar: a foto (recortada em círculo) ou o rosto padrão.
#[must_use]
pub fn avatar(size: f32, photo: Option<&Path>) -> Div {
    let circle = div()
        .flex_none()
        .size(px(size))
        .rounded_full()
        .overflow_hidden()
        .bg(theme::color(ACCENT))
        .flex()
        .items_center()
        .justify_center();
    let face = move || {
        svg()
            .data(FACE)
            .size(px(size * FILL))
            .text_color(gpui::white())
    };
    match photo.filter(|p| p.is_file()) {
        Some(path) => {
            let path = path.to_path_buf();
            let source = ImageSource::Custom(Arc::new(move |window, _| {
                Some(super::thumb::thumb(&path, size * window.scale_factor()))
            }));
            circle.child(
                img(source)
                    .size(px(size))
                    .rounded_full()
                    .object_fit(ObjectFit::Cover)
                    .with_fallback(move || face().into_any_element()),
            )
        }
        None => circle.child(face()),
    }
}

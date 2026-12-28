//! O desenho do ícone de uma linha ([`super::kind`]): a pasta na cor de
//! destaque do tema (dono, 2026-12-28), o glifo de marca na cor dela e o
//! resto no cinza do texto apagado.

use gpui::{AnyElement, IntoElement, Styled, div, px, radians, svg};

use super::kind::Kind;
use super::render::on_pill;
use crate::app::chrome::icon;
use crate::app::theme::{self, ACCENT, CARD_BG, TEXT_DIM};
use crate::workspace::icons::badge_color;

/// Lado do ícone.
const SIDE: f32 = 14.0;
/// Contraste mínimo do glifo de marca com o fundo do cartão.
const MIN_CONTRAST: f32 = 3.0;

/// O ícone de `kind`; `on`: na linha selecionada.
pub fn glyph(kind: Kind, on: bool) -> AnyElement {
    let (bytes, color) = match kind {
        Kind::Folder => (icon::FOLDER, theme::color(ACCENT)),
        Kind::Brand(id) => match (crate::icons::svg(id), brand_color(id)) {
            (Some(bytes), Some(c)) => (bytes, theme::solid(c)),
            _ => (icon::FILE, dim()),
        },
        Kind::Image => (icon::FILE_IMAGE, dim()),
        Kind::Archive => (icon::FILE_ARCHIVE, dim()),
        Kind::File => (icon::FILE, dim()),
    };
    // Na pílula de seleção (destaque) tudo fica branco: a pasta, que é da
    // cor de destaque, sumiria nela.
    let color = if on { on_pill() } else { color };
    svg()
        .data(bytes)
        .flex_none()
        .size(px(SIDE))
        .text_color(color)
        .into_any_element()
}

fn dim() -> gpui::Hsla {
    theme::color(TEXT_DIM)
}

/// A cor da marca `id` legível no cartão: quase preta ou branca vira o
/// neutro da lateral ([`badge_color`]); escura demais no escuro (Lua,
/// Helm) clareia, e clara demais no claro escurece, até ler.
fn brand_color(id: &str) -> Option<u32> {
    let light = theme::is_light();
    let raw = exodus_core::detect::color_of(id)?;
    Some(legible(badge_color(id, raw, light), light))
}

fn legible(color: u32, light: bool) -> u32 {
    let bg = theme::resolve_in(light, (CARD_BG << 8) | 0xFF) >> 8;
    let toward = if light { 0x00_0000 } else { 0xFF_FFFF };
    let mut c = color;
    for _ in 0..8 {
        if theme::contrast(c, bg) >= MIN_CONTRAST {
            break;
        }
        c = theme::over(toward, 0.2, c);
    }
    c
}

/// A seta das pastas (vazio do mesmo tamanho nos arquivos, para alinhar).
pub fn chevron(dir: bool, open: bool) -> AnyElement {
    if !dir {
        return div().flex_none().size(px(13.0)).into_any_element();
    }
    let angle: f32 = if open { 0.0 } else { -90.0 };
    gpui::svg()
        .data(icon::CHEVRON_DOWN)
        .flex_none()
        .size(px(13.0))
        .text_color(theme::color(TEXT_DIM))
        .with_transformation(gpui::Transformation::rotate(radians(angle.to_radians())))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marca_escura_clareia_no_escuro_e_clara_escurece_no_claro() {
        for light in [false, true] {
            let bg = theme::resolve_in(light, (CARD_BG << 8) | 0xFF) >> 8;
            for c in [0x00_0080, 0x0F_1689, 0xFF_E953, 0xFF_AFF3, 0x37_76AB] {
                let out = legible(c, light);
                assert!(theme::contrast(out, bg) >= MIN_CONTRAST, "{c:06x} {light}");
            }
        }
        // Cor que já lê fica como está.
        assert_eq!(legible(0x3F_A04E, false), 0x3F_A04E);
    }
}

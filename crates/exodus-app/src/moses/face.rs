//! O rosto do Moses: o mesmo avatar do Sinai (`assets/moses.svg`) até o
//! dono definir outro.

use std::sync::{Arc, LazyLock};

use gpui::{Image, ImageFormat, Img, Styled as _, img, px};

/// O tamanho que o arquivo declara.
const DECLARED: &str = r#"width="512" height="512""#;
/// Na linha da lateral.
pub const SMALL: f32 = 22.0;
/// No alto do painel.
pub const MEDIUM: f32 = 72.0;
/// No estado vazio.
pub const LARGE: f32 = 128.0;

static FACES: LazyLock<[(f32, Arc<Image>); 3]> =
    LazyLock::new(|| [SMALL, MEDIUM, LARGE].map(|s| (s, face(s))));

/// O GPUI desenha o SVG no tamanho que ele declara: aqui, o que aparece
/// (o dobro, para a tela de alta densidade).
fn face(size: f32) -> Arc<Image> {
    let px2 = size * 2.0;
    let declared = format!(r#"width="{px2}" height="{px2}""#);
    let svg = include_str!("../../assets/moses.svg").replacen(DECLARED, &declared, 1);
    Arc::new(Image::from_bytes(ImageFormat::Svg, svg.into_bytes()))
}

/// O avatar, num dos tamanhos daqui.
#[must_use]
pub fn avatar(size: f32) -> Img {
    let [small, rest @ ..] = &*FACES;
    let known = rest.iter().find(|(s, _)| (*s - size).abs() < 1.0);
    let (_, face) = known.unwrap_or(small);
    img(face.clone()).flex_none().size(px(size)).rounded_full()
}

#[cfg(test)]
mod tests {
    #[test]
    fn o_arquivo_declara_o_tamanho_que_o_codigo_troca() {
        assert!(include_str!("../../assets/moses.svg").contains(super::DECLARED));
    }
}

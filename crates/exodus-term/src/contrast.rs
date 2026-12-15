//! Contraste mínimo do texto (como o `minimum-contrast` do Ghostty): o
//! programa que pinta em RGB fixo escolheu as cores para um fundo, e com
//! o tema trocado o texto some (branco no fundo claro). Na hora de
//! desenhar, cor abaixo do mínimo é puxada para o preto ou o branco, o
//! que der mais contraste, até o contraste que ela teria no fundo oposto
//! (o de quem a escolheu): branco vira quase preto, cinza claro vira
//! cinza escuro, e o texto principal segue mais forte que o apagado.

use crate::color::Rgb;

/// Contraste mínimo (WCAG). Baixo de propósito: texto apagado que o
/// programa quis apagado (≈3:1 nos temas) fica como está.
pub(crate) const MIN_CONTRAST: f32 = 3.0;

/// `fg` legível sobre `bg`: a mesma cor se já passa do mínimo.
pub(crate) fn readable(fg: Rgb, bg: Rgb) -> Rgb {
    let lb = luminance(bg);
    if ratio(luminance(fg), lb) >= MIN_CONTRAST {
        return fg;
    }
    let to_black = ratio(0.0, lb) >= ratio(1.0, lb);
    let (target, opposite) = if to_black {
        (Rgb::new(0, 0, 0), 1.0)
    } else {
        (Rgb::new(255, 255, 255), 0.0)
    };
    // O contraste que a cor teria no fundo para o qual foi escolhida.
    let want = ratio(luminance(fg), 1.0 - opposite)
        .max(MIN_CONTRAST)
        .min(ratio(luminance(target), lb));
    // Busca binária na mistura: a menor que chega lá.
    let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
    for _ in 0..10 {
        let mid = f32::midpoint(lo, hi);
        if ratio(luminance(mix(fg, target, mid)), lb) >= want {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    mix(fg, target, hi)
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let ch = |x: u8, y: u8| {
        let v = f32::from(x) + (f32::from(y) - f32::from(x)) * t;
        // 0..=255 pela mistura de dois canais.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let v = v.round().clamp(0.0, 255.0) as u8;
        v
    };
    Rgb::new(ch(a.r, b.r), ch(a.g, b.g), ch(a.b, b.b))
}

fn luminance(c: Rgb) -> f32 {
    let lin = |v: u8| {
        let v = f32::from(v) / 255.0;
        if v <= 0.039_28 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.0722_f32.mul_add(lin(c.b), 0.2126_f32.mul_add(lin(c.r), 0.7152 * lin(c.g)))
}

fn ratio(a: f32, b: f32) -> f32 {
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAPER: Rgb = Rgb::new(0xfa, 0xf9, 0xf5);
    const CHARCOAL: Rgb = Rgb::new(0x14, 0x14, 0x13);

    fn on_paper(c: Rgb) -> f32 {
        ratio(luminance(readable(c, PAPER)), luminance(PAPER))
    }

    #[test]
    fn branco_no_fundo_claro_vira_texto_forte() {
        assert!(on_paper(Rgb::new(255, 255, 255)) >= 15.0);
    }

    #[test]
    fn hierarquia_fica_no_fundo_claro() {
        // Branco (principal) > cinza claro > cinza médio (apagado).
        let white = on_paper(Rgb::new(255, 255, 255));
        let light = on_paper(Rgb::new(0xc0, 0xc0, 0xc0));
        let dim = on_paper(Rgb::new(0x88, 0x88, 0x88));
        assert!(white > light && light > dim, "{white} {light} {dim}");
        assert!(dim >= MIN_CONTRAST);
    }

    #[test]
    fn cor_que_ja_le_fica_igual() {
        let blue = Rgb::new(0x24, 0x57, 0xb8);
        assert_eq!(readable(blue, PAPER), blue);
        let ivory = Rgb::new(0xe8, 0xe6, 0xdc);
        assert_eq!(readable(ivory, CHARCOAL), ivory);
    }

    #[test]
    fn preto_no_fundo_escuro_clareia() {
        let out = readable(Rgb::new(0, 0, 0), CHARCOAL);
        assert!(ratio(luminance(out), luminance(CHARCOAL)) >= MIN_CONTRAST);
    }
}

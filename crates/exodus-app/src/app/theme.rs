//! Tokens de cor (DESIGN.md "Tokens", tema escuro) e as regras numéricas
//! do vidro (DESIGN.md "Vidro"), com o contraste checado em teste.
//!
//! Vidro hoje: a lateral só fica translúcida se [`glass_available`] disser
//! que sim (por enquanto, só com o vidro forçado no `config.toml`); a
//! detecção de verdade (protocolo do compositor e extensão do GNOME via
//! D-Bus) é do M7 e entra nessa mesma função. Sem vidro, tudo é sólido.

use exodus_core::config::{Config, GlassMode};
use gpui::{Hsla, Rgba, rgba};

/// Fundo da janela.
pub const WINDOW_BG: u32 = 0x0016_171b;
/// Fundo do cartão do terminal até o tema chegar (sempre opaco).
pub const CARD_BG: u32 = 0x0010_1114;
/// Texto principal.
pub const TEXT: u32 = 0xe6e6_e8ff;
/// Texto secundário (branco 60%: passa 4,5:1 até sobre o vidro).
pub const TEXT_DIM: u32 = 0xffff_ff99;
/// Destaque.
pub const ACCENT: u32 = 0x3b82_f6ff;
/// Seleção na lateral (branco 8%).
pub const SELECTED: u32 = 0xffff_ff14;
/// Hover na lateral (branco 5%).
pub const HOVER: u32 = 0xffff_ff0d;
/// Borda sutil (branco 8%).
pub const BORDER: u32 = 0xffff_ff14;
/// Cartão das abas de uma sessão (branco 4%).
pub const GROUP_BG: u32 = 0xffff_ff0a;
/// Linha fina entre abas (branco 6%).
pub const DIVIDER: u32 = 0xffff_ff0f;
/// Raio do cartão do terminal.
pub const CARD_RADIUS: f32 = 10.0;
/// Raio da pílula/cartões da lateral.
pub const PILL_RADIUS: f32 = 8.0;
/// Margem do cartão até a borda.
pub const CARD_MARGIN: f32 = 8.0;
/// Fonte da interface.
pub const UI_FONT: &str = "Inter";

/// Opacidade padrão da lateral sobre o vidro (94%, intensidade 12).
pub const SIDEBAR_OPACITY: f32 = 0.94;
/// Opacidade mínima permitida da lateral (90%): abaixo disso o texto
/// secundário sobre aba selecionada não passa 4,5:1 com branco atrás.
pub const SIDEBAR_MIN_OPACITY: f32 = 0.90;
/// Opacidade dos flutuantes (busca, menus): dentro de 90–92%.
pub const FLOAT_OPACITY: f32 = 0.90;
/// Borda dos flutuantes (branco 8%, dentro de 6–10%).
pub const FLOAT_BORDER: u32 = 0xffff_ff14;
/// Brilho fino do topo dos flutuantes (branco 12%, o máximo).
pub const FLOAT_SHINE: u32 = 0xffff_ff1e;
/// Sombra dos flutuantes: desfoque 20 px, opacidade 22%.
pub const FLOAT_SHADOW_BLUR: f32 = 20.0;
/// Opacidade da sombra dos flutuantes (≤ 25%).
pub const FLOAT_SHADOW_ALPHA: f32 = 0.22;
/// Tinta dos flutuantes: o fundo do tema um pouco mais claro.
pub const FLOAT_TINT: u32 = 0x0020_2126;

/// O compositor pode desfocar o fundo? Por enquanto só quando o vidro
/// está forçado (`[appearance] glass = "on"`); Automático = sólido até o
/// M7 detectar o suporte.
#[must_use]
pub fn glass_available(cfg: &Config) -> bool {
    cfg.appearance.glass == GlassMode::On
}

/// Opacidade da lateral para a intensidade do config (0–20 no slider =
/// 0–10% de transparência), nunca abaixo do mínimo.
#[must_use]
pub fn sidebar_opacity(intensity: u8) -> f32 {
    (1.0 - f32::from(intensity.min(20)) / 200.0).max(SIDEBAR_MIN_OPACITY)
}

/// `0xRRGGBB` com opacidade `alpha` (0–1).
#[must_use]
pub fn with_alpha(rgb: u32, alpha: f32) -> Rgba {
    let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u32;
    rgba((rgb << 8) | a)
}

/// Cor `0xRRGGBBAA` como `Hsla`.
#[must_use]
pub fn color(rgba_hex: u32) -> Hsla {
    rgba(rgba_hex).into()
}

/// `fg` (`0xRRGGBB`) com opacidade `alpha` sobre `bg` (`0xRRGGBB`).
#[must_use]
pub fn over(fg: u32, alpha: f32, bg: u32) -> u32 {
    let mix = |shift: u32| {
        let (f, b) = (((fg >> shift) & 0xFF) as f32, ((bg >> shift) & 0xFF) as f32);
        ((f * alpha + b * (1.0 - alpha)).round() as u32) << shift
    };
    mix(16) | mix(8) | mix(0)
}

/// Razão de contraste WCAG entre duas cores `0xRRGGBB`.
#[must_use]
pub fn contrast(a: u32, b: u32) -> f32 {
    let (la, lb) = (
        crate::workspace::icons::luminance(a),
        crate::workspace::icons::luminance(b),
    );
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Texto `0xRRGGBBAA` desenhado sobre um fundo `0xRRGGBB`.
    fn text_on(text: u32, bg: u32) -> u32 {
        over(text >> 8, (text & 0xFF) as f32 / 255.0, bg)
    }

    /// Camadas da lateral sobre o vidro: cartão da sessão, seleção e
    /// hover (seleção e hover não se somam: o hover troca o fundo).
    const SIDEBAR_LAYERS: [&[u32]; 5] = [
        &[],
        &[GROUP_BG],
        &[GROUP_BG, SELECTED],
        &[GROUP_BG, HOVER],
        &[SELECTED],
    ];
    /// Camadas dos flutuantes (linha selecionada ou com hover).
    const FLOAT_LAYERS: [&[u32]; 3] = [&[], &[SELECTED], &[HOVER]];

    /// Fundos no pior caso: vidro na opacidade dada com branco ou preto
    /// atrás, puro e com cada pilha de camadas por cima.
    fn worst_cases(tint: u32, opacity: f32, layers: &[&[u32]]) -> Vec<u32> {
        let mut out = Vec::new();
        for behind in [0xFF_FFFF, 0x00_0000] {
            for stack in layers {
                let mut bg = over(tint, opacity, behind);
                for layer in *stack {
                    bg = text_on(*layer, bg);
                }
                out.push(bg);
            }
        }
        out
    }

    #[test]
    fn opacidade_da_lateral_segue_as_regras() {
        assert!((sidebar_opacity(12) - SIDEBAR_OPACITY).abs() < 1e-6);
        assert!((sidebar_opacity(20) - SIDEBAR_MIN_OPACITY).abs() < 1e-6);
        assert!((sidebar_opacity(200) - SIDEBAR_MIN_OPACITY).abs() < 1e-6);
        assert!((sidebar_opacity(0) - 1.0).abs() < 1e-6);
        assert!((0.90..=0.92).contains(&FLOAT_OPACITY));
        assert!(FLOAT_SHADOW_ALPHA <= 0.25 && (16.0..=24.0).contains(&FLOAT_SHADOW_BLUR));
        assert!((FLOAT_SHINE & 0xFF) as f32 / 255.0 <= 0.12 + 1e-3);
    }

    #[test]
    fn texto_sobre_vidro_passa_4_5_no_pior_caso() {
        let mut backgrounds = worst_cases(WINDOW_BG, SIDEBAR_MIN_OPACITY, &SIDEBAR_LAYERS);
        backgrounds.extend(worst_cases(FLOAT_TINT, FLOAT_OPACITY, &FLOAT_LAYERS));
        backgrounds.push(WINDOW_BG);
        for bg in backgrounds {
            for text in [TEXT, TEXT_DIM] {
                let ratio = contrast(text_on(text, bg), bg);
                assert!(ratio >= 4.5, "texto {text:08x} sobre {bg:06x}: {ratio:.2}");
            }
        }
    }

    #[test]
    fn vidro_so_quando_forcado_por_enquanto() {
        let mut cfg = Config::default();
        assert!(!glass_available(&cfg));
        cfg.appearance.glass = GlassMode::On;
        assert!(glass_available(&cfg));
    }
}

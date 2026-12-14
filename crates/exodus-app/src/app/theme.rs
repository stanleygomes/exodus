//! Tokens de cor (DESIGN.md "Tokens") e as regras numéricas do vidro
//! (DESIGN.md "Vidro"), com o contraste checado em teste.
//!
//! A casca é escrita com os tokens escuros abaixo; no modo claro cada cor
//! passa por [`resolve`] na hora de pintar ([`color`], [`with_alpha`],
//! [`solid`]) e vira a equivalente clara (`light.rs`: tabela dos tokens e
//! das cores de destaque, véu branco → véu preto). Trocar o modo é só
//! [`set_light`] e redesenhar: nada guarda cor resolvida.
//!
//! Quem decide se a lateral fica translúcida é `crate::glass` (modo do
//! config + protocolo do compositor ou extensão do GNOME); sem vidro,
//! tudo é sólido.

pub mod chrome;
mod light;

use std::sync::atomic::{AtomicBool, Ordering};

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
/// Item selecionado na lateral e no menu das configurações (dono,
/// 2026-12-14): mais destacado que [`SELECTED`]. Escuro, branco 11%;
/// claro, pílula azul sólida com texto branco, como no Mac (`light.rs`,
/// [`on_selected`]).
pub const ROW_SELECTED: u32 = 0xffff_ff1c;
/// Raio da pílula da aba na lateral (bem arredondada, como no Rex).
pub const ROW_RADIUS: f32 = 11.0;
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
/// Raio dos cartões dos painéis (bem arredondado; dono, 2026-12-14).
pub const PANE_RADIUS: f32 = 14.0;
/// Raio da pílula/cartões da lateral.
pub const PILL_RADIUS: f32 = 8.0;
/// Margem do cartão até a borda.
pub const CARD_MARGIN: f32 = 8.0;
/// Fonte da interface.
pub const UI_FONT: &str = "Inter"; // no-i18n: fonte

/// Opacidade padrão da lateral sobre o vidro (94%, intensidade 12).
pub const SIDEBAR_OPACITY: f32 = 0.94;
/// Opacidade mínima permitida da lateral (90%): abaixo disso o texto
/// secundário sobre aba selecionada não passa 4,5:1 com branco atrás.
pub const SIDEBAR_MIN_OPACITY: f32 = 0.90;
/// Opacidade dos flutuantes (busca, menus): 97%. Sem desfoque de verdade
/// (o GPUI não desfoca o próprio conteúdo), 90% deixava o texto do
/// terminal legível atrás da busca, sobretudo no modo claro.
pub const FLOAT_OPACITY: f32 = 0.97;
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

/// A casca está no modo claro (vale para todas as janelas).
static LIGHT: AtomicBool = AtomicBool::new(false);

/// Liga ou desliga o modo claro da casca; `true` = mudou (redesenhe).
pub fn set_light(light: bool) -> bool {
    LIGHT.swap(light, Ordering::Relaxed) != light
}

/// Segue o modo do config (Automático = o `color-scheme` do sistema) e
/// redesenha todas as janelas se mudou.
pub fn follow_mode(config: &exodus_core::config::Config, system_dark: bool, cx: &mut gpui::App) {
    let dark = crate::settings::look::is_dark(config.appearance.mode, system_dark);
    if set_light(!dark) {
        cx.refresh_windows();
    }
}

/// Cor do texto `token` dentro do item selecionado ([`ROW_SELECTED`]):
/// no claro a pílula é azul, então todo texto vira branco (branco
/// translúcido não passa 4,5:1 nesse azul); no escuro fica o token.
#[must_use]
pub fn on_selected(token: u32) -> Hsla {
    if is_light() {
        solid(0xFF_FFFF)
    } else {
        color(token)
    }
}

/// A casca está no modo claro?
#[must_use]
pub fn is_light() -> bool {
    LIGHT.load(Ordering::Relaxed)
}

/// A cor `0xRRGGBBAA` escrita com os tokens escuros, no modo em uso.
#[must_use]
pub fn resolve(rgba_hex: u32) -> u32 {
    resolve_in(is_light(), rgba_hex)
}

/// [`resolve`] com o modo dado (testes, prévia).
#[must_use]
pub fn resolve_in(light: bool, rgba_hex: u32) -> u32 {
    if let Some(c) = chrome::swap(rgba_hex) {
        c
    } else if light {
        light::resolve(rgba_hex)
    } else {
        rgba_hex
    }
}

/// Fundo opaco `0xRRGGBB` (janela, cartão) no modo em uso.
#[must_use]
pub fn solid(rgb: u32) -> Hsla {
    color((rgb << 8) | 0xFF)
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
    let rgb = resolve((rgb << 8) | 0xFF) >> 8;
    rgba((rgb << 8) | a)
}

/// Cor `0xRRGGBBAA` como `Hsla`, no modo em uso.
#[must_use]
pub fn color(rgba_hex: u32) -> Hsla {
    rgba(resolve(rgba_hex)).into()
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
    /// atrás, puro e com cada pilha de camadas por cima, no modo dado.
    fn worst_cases(light: bool, tint: u32, opacity: f32, layers: &[&[u32]]) -> Vec<u32> {
        let tint = resolve_in(light, (tint << 8) | 0xFF) >> 8;
        let mut out = Vec::new();
        for behind in [0xFF_FFFF, 0x00_0000] {
            for stack in layers {
                let mut bg = over(tint, opacity, behind);
                for layer in *stack {
                    bg = text_on(resolve_in(light, *layer), bg);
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
        assert!((0.96..=0.98).contains(&FLOAT_OPACITY));
        assert!(FLOAT_SHADOW_ALPHA <= 0.25 && (16.0..=24.0).contains(&FLOAT_SHADOW_BLUR));
        assert!((FLOAT_SHINE & 0xFF) as f32 / 255.0 <= 0.12 + 1e-3);
    }

    #[test]
    fn branco_na_pilula_azul_do_claro_passa_4_5() {
        let pill = resolve_in(true, ROW_SELECTED) >> 8;
        assert!(contrast(0xFF_FFFF, pill) >= 4.5);
    }

    #[test]
    fn texto_sobre_vidro_passa_4_5_no_pior_caso_nos_dois_modos() {
        for light in [false, true] {
            let mut backgrounds =
                worst_cases(light, WINDOW_BG, SIDEBAR_MIN_OPACITY, &SIDEBAR_LAYERS);
            if !light {
                // No claro a pílula é azul opaca com texto branco (abaixo).
                let selected: &[&[u32]] = &[&[ROW_SELECTED]];
                backgrounds.extend(worst_cases(light, WINDOW_BG, SIDEBAR_MIN_OPACITY, selected));
            }
            backgrounds.extend(worst_cases(light, FLOAT_TINT, FLOAT_OPACITY, &FLOAT_LAYERS));
            backgrounds.extend(worst_cases(light, CARD_BG, 1.0, &FLOAT_LAYERS));
            for bg in backgrounds {
                for text in [TEXT, TEXT_DIM].map(|t| resolve_in(light, t)) {
                    let ratio = contrast(text_on(text, bg), bg);
                    assert!(
                        ratio >= 4.5,
                        "claro={light} {text:08x} sobre {bg:06x}: {ratio:.2}"
                    );
                }
            }
        }
    }
}

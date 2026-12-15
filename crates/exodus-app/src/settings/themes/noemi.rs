//! Noemi (dono, 2026-12-15): tons quentes, laranja nos detalhes. O
//! escuro tem lateral grafite e terminal carvão (o contraste entre os dois
//! separa a lateral); o claro, lateral cinza e terminal marfim. O destaque
//! (borda do painel focado, marca da aba) é um coral.

use super::{TermTheme, builtin, rgb};
use crate::app::theme::chrome::Chrome;

/// Nome do Noemi escuro.
pub const NOEMI: &str = "Noemi"; // no-i18n: nome de tema
/// Nome do Noemi claro.
pub const NOEMI_LIGHT: &str = "Noemi Light"; // no-i18n: nome de tema

/// Coral: o destaque no escuro.
const CORAL: u32 = 0xd9_7757;
/// Coral escurecido: passa 4,5:1 com texto branco (pílula do claro).
const CORAL_DEEP: u32 = 0xb8_532f;

/// Noemi escuro: lateral grafite, terminal carvão, aba com tom laranja.
#[must_use]
pub fn noemi() -> TermTheme {
    let mut t = builtin(
        NOEMI,
        0xe8_e6dc,
        0x14_1413,
        [
            0x2b_2a27, 0xef_6f6c, 0x93_c47d, 0xe9_b565, 0x74_a8ec, 0xc9_9be8, 0x6e_c6bd, 0xc2_c0b6,
            0x5e_5d59, 0xff_8a80, 0xa8_d597, 0xf2_cc80, 0x93_bbf2, 0xdb_a9f2, 0x8e_d8d2, 0xfa_f9f5,
        ],
    );
    t.cursor = Some(rgb(CORAL));
    t.chrome = Chrome {
        sidebar: Some(0x2b_2a27),
        card: Some(0x14_1413),
        selected: Some(0x4a_2c22),
        text: Some(0xec_eae2),
        text_dim: Some(0xb0_ada4),
        accent: Some(CORAL),
    };
    t
}

/// Noemi claro: lateral cinza, terminal marfim, aba em pílula laranja.
#[must_use]
pub fn noemi_light() -> TermTheme {
    let mut t = builtin(
        NOEMI_LIGHT,
        0x2b_2a27,
        0xfa_f9f5,
        [
            0x2b_2a27, 0xb4_282e, 0x3d_7a2a, 0x8a_5a00, 0x24_57b8, 0x8a_3fa8, 0x0e_6e70, 0x6b_6964,
            0x5e_5c56, 0xc8_3a3f, 0x4a_8a36, 0x9c_6a00, 0x2f_66cc, 0x9c_4dbb, 0x14_8086, 0x8a_8780,
        ],
    );
    t.cursor = Some(rgb(CORAL_DEEP));
    t.chrome = Chrome {
        sidebar: Some(0xe4_e3de),
        card: Some(0xfa_f9f5),
        selected: Some(CORAL_DEEP),
        text: Some(0x1f_1e1c),
        text_dim: Some(0x5e_5c56),
        accent: Some(CORAL_DEEP),
    };
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::theme::contrast;

    #[test]
    fn noemi_escuro_tem_contraste() {
        let t = noemi();
        let c = t.chrome;
        let (text, dim) = (c.text.unwrap(), c.text_dim.unwrap());
        for bg in [c.sidebar, c.selected, c.card].map(Option::unwrap) {
            assert!(contrast(text, bg) >= 7.0, "texto sobre {bg:06x}");
            assert!(contrast(dim, bg) >= 4.5, "secundário sobre {bg:06x}");
        }
        assert!(contrast(CORAL, c.card.unwrap()) >= 4.5, "borda do foco");
    }

    #[test]
    fn noemi_claro_tem_contraste() {
        let t = noemi_light();
        let c = t.chrome;
        let (text, dim) = (c.text.unwrap(), c.text_dim.unwrap());
        for bg in [c.sidebar, c.card].map(Option::unwrap) {
            assert!(contrast(text, bg) >= 7.0, "texto sobre {bg:06x}");
            assert!(contrast(dim, bg) >= 4.5, "secundário sobre {bg:06x}");
        }
        // No claro o texto da aba selecionada é branco.
        assert!(contrast(0xff_ffff, c.selected.unwrap()) >= 4.5);
    }
}

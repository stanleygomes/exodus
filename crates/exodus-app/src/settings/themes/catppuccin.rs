//! Catppuccin (dono, 2026-12-23; paleta oficial, catppuccin.com, licença
//! MIT): Mocha no escuro e Latte no claro, malva no destaque. O Mocha
//! passa no `exodus theme check` com as cores oficiais. No Latte, cinco
//! cores ANSI (verde, amarelo, azul, rosa, ciano) e o texto da lateral
//! escurecem até passar 4,5:1 e 7:1 sobre o fundo claro.

use super::{TermTheme, builtin};
use crate::app::theme::chrome::Chrome;

/// Nome do Catppuccin escuro (Mocha).
pub const CATPPUCCIN: &str = "Catppuccin Mocha"; // no-i18n: nome de tema
/// Nome do Catppuccin claro (Latte).
pub const CATPPUCCIN_LIGHT: &str = "Catppuccin Latte"; // no-i18n: nome de tema

/// Malva do Latte: a pílula da aba selecionada (branco passa 5,4:1).
const MAUVE_LATTE: u32 = 0x88_39ef;

/// Mocha: fundo base #1e1e2e, lateral mantle, destaque malva.
#[must_use]
pub fn catppuccin() -> TermTheme {
    let mut t = builtin(
        CATPPUCCIN,
        0xcd_d6f4,
        0x1e_1e2e,
        [
            0x45_475a, 0xf3_8ba8, 0xa6_e3a1, 0xf9_e2af, 0x89_b4fa, 0xf5_c2e7, 0x94_e2d5, 0xba_c2de,
            0x58_5b70, 0xf3_8ba8, 0xa6_e3a1, 0xf9_e2af, 0x89_b4fa, 0xf5_c2e7, 0x94_e2d5, 0xa6_adc8,
        ],
    );
    t.chrome = Chrome {
        sidebar: Some(0x18_1825),
        card: Some(0x1e_1e2e),
        selected: Some(0x31_3244),
        text: Some(0xcd_d6f4),
        text_dim: Some(0xa6_adc8),
        accent: Some(0xcb_a6f7),
    };
    t
}

/// Latte: fundo base #eff1f5, lateral mantle, pílula malva.
#[must_use]
pub fn catppuccin_light() -> TermTheme {
    let mut t = builtin(
        CATPPUCCIN_LIGHT,
        0x4c_4f69,
        0xef_f1f5,
        [
            0x5c_5f77, 0xd2_0f39, 0x32_7c21, 0x99_6114, 0x17_61f5, 0xc5_1e98, 0x13_797e, 0xac_b0be,
            0x6c_6f85, 0xd2_0f39, 0x40_a02b, 0xdf_8e1d, 0x1e_66f5, 0xea_76cb, 0x17_9299, 0xbc_c0cc,
        ],
    );
    t.cursor = Some(super::rgb(0xdc_8a78));
    t.chrome = Chrome {
        sidebar: Some(0xe6_e9ef),
        card: Some(0xef_f1f5),
        selected: Some(MAUVE_LATTE),
        // O #4c4f69 do Latte dá 6,6:1 sobre a lateral.
        text: Some(0x47_4962),
        text_dim: Some(0x5c_5f77),
        accent: Some(MAUVE_LATTE),
    };
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::theme::contrast;
    use crate::settings::themes::check::{Issue, check, theme_file};

    #[test]
    fn mocha_passa_no_check_sem_aviso() {
        let t = catppuccin();
        let r = check("Mocha de teste", &theme_file(&t));
        assert!(r.ok() && r.issues.is_empty(), "{:?}", r.issues);
        assert!(t.is_dark());
    }

    #[test]
    fn latte_passa_no_check_fora_da_pilula() {
        let t = catppuccin_light();
        let r = check("Latte de teste", &theme_file(&t));
        // No claro o texto da aba selecionada é branco, não o `text`.
        let fora = r.issues.iter().filter(|i| match i {
            Issue::LowContrast { what, .. } => !what.ends_with("/exodus-selected"),
            _ => true,
        });
        assert!(r.ok() && fora.count() == 0, "{:?}", r.issues);
        assert!(!t.is_dark());
        assert!(contrast(0xff_ffff, MAUVE_LATTE) >= 4.5);
    }
}

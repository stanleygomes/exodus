//! O modo claro da casca (DESIGN.md "Tokens", coluna Claro; estilo Rex
//! macOS e Apple): cada cor escrita com os tokens escuros vira a
//! equivalente clara. A opacidade de quem chama é mantida.
//!
//! - Tokens e fundos escuros: tabela [`SURFACES`] (janela `#ececee`,
//!   cartão branco, texto quase preto).
//! - Cores de destaque claras (pensadas para fundo escuro): tabela
//!   [`ACCENTS`], o mesmo tom escurecido para passar 4,5:1 no fundo claro.
//! - Véu branco translúcido (seleção, hover, bordas, texto secundário):
//!   vira véu preto; os fracos (< 25%) a 3/4 da opacidade, como na Apple
//!   (seleção branco 8% → preto 6%).
//! - O brilho fino do topo dos flutuantes continua branco.
//! - O resto (cores de marca, sombras pretas, branco opaco) fica igual.

/// Fundos e texto: `(escuro, claro)`, `0xRRGGBB`.
const SURFACES: &[(u32, u32)] = &[
    (0x16_171b, 0xec_ecee), // janela (e a tinta do vidro da lateral)
    (0x10_1114, 0xff_ffff), // cartão: painel, configurações, notas
    (0x20_2126, 0xf7_f7f9), // tinta dos flutuantes (busca, menus, avisos)
    (0x1c_1d22, 0xf2_f2f4), // campos opacos (um tom fora do cartão)
    (0xe6_e6e8, 0x1d_1d1f), // texto principal
    (0x3a_1616, 0xfd_e2e2), // fundo vermelho escuro (conflito, removido)
    (0x3a_2810, 0xfd_efd5), // fundo âmbar escuro (aviso)
];

/// Destaques: `(escuro, claro)`, `0xRRGGBB`.
const ACCENTS: &[(u32, u32)] = &[
    (0x3b_82f6, 0x25_63eb), // destaque (DESIGN: #2563eb no claro)
    (0x25_63eb, 0x1d_4ed8), // destaque no hover
    (0xf8_7171, 0xb9_1c1c),
    (0xef_4444, 0xb9_1c1c),
    (0xff_b4b4, 0xb9_1c1c),
    (0x4a_de80, 0x16_6534),
    (0x22_c55e, 0x16_6534),
    (0x34_d399, 0x04_7857),
    (0x60_a5fa, 0x1d_4ed8),
    (0x93_c5fd, 0x1e_40af),
    (0xa7_8bfa, 0x6d_28d9),
    (0xf0_abfc, 0xa2_1caf),
    (0xfa_cc15, 0x85_4d0e),
    (0xfb_bf24, 0x92_400e),
    (0xf5_9e0b, 0x92_400e),
    (0xfb_923c, 0x9a_3412),
    (0xf4_72b6, 0xbe_185d),
    (0x22_d3ee, 0x0e_7490),
    (0xa3_e635, 0x3f_6212),
    (0xa3_a3a3, 0x52_5252),
];

/// Brilho do topo dos flutuantes no claro: branco 70% sobre a tinta clara.
const SHINE: u32 = 0xffff_ffb3;

/// Abaixo disso (25%) o véu é fundo e fica a 3/4 da opacidade.
const FAINT: u32 = 0x40;

/// A cor `0xRRGGBBAA` (tokens escuros) no modo claro.
pub(super) fn resolve(rgba_hex: u32) -> u32 {
    if rgba_hex == super::ROW_SELECTED {
        // O item selecionado no claro é a pílula azul do Mac (dono,
        // 2026-12-14), não um véu escuro; o texto vira branco.
        return (ACCENTS[0].1 << 8) | 0xFF;
    }
    if rgba_hex == super::FLOAT_SHINE {
        // O brilho do topo dos flutuantes continua branco (é luz, não véu).
        return SHINE;
    }
    let (rgb, alpha) = (rgba_hex >> 8, rgba_hex & 0xFF);
    if rgb == 0xFF_FFFF && alpha < 0xFF {
        let alpha = if alpha < FAINT {
            (alpha * 3 + 2) / 4
        } else {
            alpha
        };
        return alpha;
    }
    SURFACES
        .iter()
        .chain(ACCENTS)
        .find(|(dark, _)| *dark == rgb)
        .map_or(rgba_hex, |(_, light)| (light << 8) | alpha)
}

#[cfg(test)]
mod tests {
    use super::super::{CARD_BG, SELECTED, TEXT, TEXT_DIM, WINDOW_BG, contrast, over};
    use super::*;

    #[test]
    fn tokens_do_design() {
        assert_eq!(resolve(WINDOW_BG << 8 | 0xFF), 0xecec_eeff);
        assert_eq!(resolve(CARD_BG << 8 | 0xFF), 0xffff_ffff);
        // Seleção: branco 8% → preto 6%.
        assert_eq!(resolve(SELECTED), 0x0000_000f);
        assert_eq!(resolve(TEXT), 0x1d1d_1fff);
        assert_eq!(resolve(TEXT_DIM), 0x0000_0099);
        // Selecionado: pílula azul, que segura texto branco.
        assert_eq!(resolve(super::super::ROW_SELECTED), 0x2563_ebff);
        // Opacidade de quem chama fica; branco opaco e marca ficam.
        assert_eq!(resolve(0x3b82_f633), 0x2563_eb33);
        assert_eq!(resolve(0xffff_ffff), 0xffff_ffff);
        assert_eq!(resolve(0x5fa0_4eff), 0x5fa0_4eff);
    }

    #[test]
    fn destaque_claro_passa_4_5_no_fundo_da_janela() {
        let bg = resolve(WINDOW_BG << 8 | 0xFF) >> 8;
        for (dark, light) in ACCENTS.iter().skip(1) {
            let ratio = contrast(*light, bg);
            assert!(ratio >= 4.5, "{dark:06x} → {light:06x}: {ratio:.2}");
        }
        // O destaque é fundo de botão com texto branco.
        assert!(contrast(0xFF_FFFF, ACCENTS[0].1) >= 4.5);
    }

    #[test]
    fn fundos_coloridos_claros_deixam_o_texto_legivel() {
        let text = resolve(TEXT) >> 8;
        for (dark, light) in &SURFACES[5..] {
            let ratio = contrast(text, *light);
            assert!(ratio >= 7.0, "{dark:06x} → {light:06x}: {ratio:.2}");
        }
        let dim = over(0, (resolve(TEXT_DIM) & 0xFF) as f32 / 255.0, 0xFF_FFFF);
        assert!(contrast(dim, 0xFF_FFFF) >= 4.5);
    }
}

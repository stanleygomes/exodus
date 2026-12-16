//! As cores da casca que um tema pode trocar (dono, 2026-12-14: "criar
//! tema novo só mexendo em parâmetros"). Vêm das chaves `exodus-*` do
//! arquivo do tema (`settings::themes`); o que o tema não diz fica com o
//! token de sempre (escuro, ou o claro de `light.rs`).
//!
//! Guardadas em atômicos: [`super::resolve`] roda a cada cor pintada.

use std::sync::atomic::{AtomicU32, Ordering};

/// Cores da casca de um tema, `0xRRGGBB`; `None` = a padrão.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Chrome {
    /// Fundo da janela, da lateral e dos flutuantes (busca, menus, dicas)
    /// (`exodus-sidebar`).
    pub sidebar: Option<u32>,
    /// Fundo do cartão dos painéis (`exodus-card`; padrão: o fundo do
    /// terminal nos temas importados).
    pub card: Option<u32>,
    /// Aba selecionada na lateral (`exodus-selected`).
    pub selected: Option<u32>,
    /// Texto principal (`exodus-text`).
    pub text: Option<u32>,
    /// Texto secundário (`exodus-text-dim`).
    pub text_dim: Option<u32>,
    /// Destaque: foco, botões, links (`exodus-accent`).
    pub accent: Option<u32>,
}

impl Chrome {
    /// Lê uma chave `exodus-*`; `false` = não é chave da casca.
    pub fn set(&mut self, key: &str, value: u32) -> bool {
        let slot = match key {
            "exodus-sidebar" => &mut self.sidebar,
            "exodus-card" => &mut self.card,
            "exodus-selected" => &mut self.selected,
            "exodus-text" => &mut self.text,
            "exodus-text-dim" => &mut self.text_dim,
            "exodus-accent" => &mut self.accent,
            _ => return false,
        };
        *slot = Some(value);
        true
    }
}

/// Sem troca (`0` não serve: preto é cor válida).
const NONE: u32 = u32::MAX;

static SLOTS: [AtomicU32; 6] = [const { AtomicU32::new(NONE) }; 6];

fn fields(c: &Chrome) -> [Option<u32>; 6] {
    [c.sidebar, c.card, c.selected, c.text, c.text_dim, c.accent]
}

/// Põe as cores do tema em uso; `true` = mudou (redesenhe).
pub fn set(chrome: &Chrome) -> bool {
    let mut changed = false;
    for (slot, v) in SLOTS.iter().zip(fields(chrome)) {
        let v = v.map_or(NONE, |c| c & 0xFF_FFFF);
        changed |= slot.swap(v, Ordering::Relaxed) != v;
    }
    changed
}

/// A troca do token `0xRRGGBBAA` pelas cores em uso; `None` = não há.
pub(super) fn swap(rgba_hex: u32) -> Option<u32> {
    let now = SLOTS.each_ref().map(|s| s.load(Ordering::Relaxed));
    swap_in(&now, rgba_hex)
}

/// [`swap`] com as cores dadas (`NONE` = sem troca), sem estado global.
fn swap_in(slots: &[u32; 6], rgba_hex: u32) -> Option<u32> {
    let (rgb, alpha) = (rgba_hex >> 8, rgba_hex & 0xFF);
    let index = match rgba_hex {
        super::ROW_SELECTED => 2,
        super::TEXT_DIM => 4,
        // Flutuante no tom da lateral: o cinza-azulado padrão destoava
        // de tema quente (dono, 2026-12-16).
        _ if rgb == super::WINDOW_BG || rgb == super::FLOAT_TINT => 0,
        _ if rgb == super::CARD_BG => 1,
        _ if rgb == super::TEXT >> 8 => 3,
        _ if rgb == super::ACCENT >> 8 => 5,
        _ => return None,
    };
    let v = slots[index];
    (v != NONE).then(|| {
        // Seleção e texto secundário são véus no padrão; no tema, opacos.
        let alpha = if matches!(index, 2 | 4) { 0xFF } else { alpha };
        (v << 8) | alpha
    })
}

#[cfg(test)]
mod tests {
    use super::super::{ACCENT, CARD_BG, ROW_SELECTED, TEXT_DIM, WINDOW_BG};
    use super::*;

    #[test]
    fn troca_so_o_que_o_tema_diz_e_guarda_a_opacidade() {
        let mut slots = [NONE; 6];
        assert_eq!(swap_in(&slots, (WINDOW_BG << 8) | 0xFF), None);
        let c = Chrome {
            sidebar: Some(0x27_2a32),
            selected: Some(0x37_3a41),
            text_dim: Some(0x8c_9095),
            ..Chrome::default()
        };
        for (s, v) in slots.iter_mut().zip(fields(&c)) {
            *s = v.unwrap_or(NONE);
        }
        assert_eq!(swap_in(&slots, (WINDOW_BG << 8) | 0xF0), Some(0x272a_32f0));
        let float = (super::super::FLOAT_TINT << 8) | 0xF7;
        assert_eq!(
            swap_in(&slots, float),
            Some(0x272a_32f7),
            "flutuante no tom"
        );
        assert_eq!(swap_in(&slots, ROW_SELECTED), Some(0x373a_41ff));
        assert_eq!(swap_in(&slots, TEXT_DIM), Some(0x8c90_95ff));
        assert_eq!(swap_in(&slots, (CARD_BG << 8) | 0xFF), None);
        assert_eq!(swap_in(&slots, ACCENT), None);
        assert_eq!(swap_in(&slots, 0xffff_ff14), None, "véu fica");
    }

    #[test]
    fn le_as_chaves_exodus() {
        let mut c = Chrome::default();
        assert!(c.set("exodus-sidebar", 1) && c.set("exodus-text-dim", 2));
        assert!(!c.set("background", 3));
        assert_eq!((c.sidebar, c.text_dim, c.card), (Some(1), Some(2), None));
    }
}

//! Dracula (paleta oficial, draculatheme.com, licença MIT): roxo no
//! destaque, lateral um tom abaixo do terminal. Nasceu do teste da skill
//! para agentes (dono, 2026-12-22): um agente criou o arquivo só com a
//! skill, e as cores dele, que passaram no `exodus theme check` sem
//! aviso, viraram embutido.

use super::{TermTheme, builtin};
use crate::app::theme::chrome::Chrome;

/// Nome do Dracula.
pub const DRACULA: &str = "Dracula"; // no-i18n: nome de tema

/// Dracula: fundo #282a36, texto #f8f8f2, destaque roxo.
#[must_use]
pub fn dracula() -> TermTheme {
    let mut t = builtin(
        DRACULA,
        0xf8_f8f2,
        0x28_2a36,
        [
            0x21_222c, 0xff_5555, 0x50_fa7b, 0xf1_fa8c, 0xbd_93f9, 0xff_79c6, 0x8b_e9fd, 0xf8_f8f2,
            0x62_72a4, 0xff_6e6e, 0x69_ff94, 0xff_ffa5, 0xd6_acff, 0xff_92df, 0xa4_ffff, 0xff_ffff,
        ],
    );
    t.chrome = Chrome {
        sidebar: Some(0x21_222c),
        card: Some(0x28_2a36),
        selected: Some(0x44_475a),
        text: Some(0xf8_f8f2),
        // O #6272a4 do Dracula não passa 4,5:1 sobre a aba selecionada.
        text_dim: Some(0xba_bed8),
        accent: Some(0xbd_93f9),
    };
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::themes::check::check;

    #[test]
    fn dracula_passa_no_check_sem_aviso() {
        let t = dracula();
        let mut text = String::from("background = #282a36\nforeground = #f8f8f2\n");
        for (i, c) in &t.palette {
            text.push_str(&format!(
                "palette = {i}=#{:06x}\n",
                super::super::to_u32(*c)
            ));
        }
        let c = t.chrome;
        for (k, v) in [
            ("sidebar", c.sidebar),
            ("card", c.card),
            ("selected", c.selected),
            ("text", c.text),
            ("text-dim", c.text_dim),
            ("accent", c.accent),
        ] {
            text.push_str(&format!("exodus-{k} = #{:06x}\n", v.unwrap()));
        }
        let r = check("Dracula de teste", &text);
        assert!(r.ok() && r.issues.is_empty(), "{:?}", r.issues);
        assert!(t.is_dark());
    }
}

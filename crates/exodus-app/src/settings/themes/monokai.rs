//! Monokai (dono, 2026-12-23): a paleta clássica de Wimer Hazenberg,
//! fundo oliva escuro e o rosa das palavras-chave como destaque (o verde
//! #a6e22e, limão, gritava na casca). Duas cores clareadas um tom para
//! passar no `exodus theme check`: o rosa (vermelho ANSI e destaque,
//! #f92672 dava 3,9:1) e o texto secundário sobre a aba selecionada.

use super::{TermTheme, builtin};
use crate::app::theme::chrome::Chrome;

/// Nome do Monokai.
pub const MONOKAI: &str = "Monokai"; // no-i18n: nome de tema

/// Monokai: fundo #272822, texto #f8f8f2, destaque rosa.
#[must_use]
pub fn monokai() -> TermTheme {
    let mut t = builtin(
        MONOKAI,
        0xf8_f8f2,
        0x27_2822,
        [
            0x27_2822, 0xfc_4a88, 0xa6_e22e, 0xf4_bf75, 0x66_d9ef, 0xae_81ff, 0xa1_efe4, 0xf8_f8f2,
            0x75_715e, 0xfd_5f97, 0xa6_e22e, 0xf4_bf75, 0x66_d9ef, 0xae_81ff, 0xa1_efe4, 0xf9_f8f5,
        ],
    );
    t.chrome = Chrome {
        sidebar: Some(0x1e_1f1c),
        card: Some(0x27_2822),
        selected: Some(0x3e_3d32),
        text: Some(0xf8_f8f2),
        text_dim: Some(0xb3_ad93),
        accent: Some(0xfc_4a88),
    };
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::themes::check::{check, theme_file};

    #[test]
    fn monokai_passa_no_check_sem_aviso() {
        let t = monokai();
        let r = check("Monokai de teste", &theme_file(&t));
        assert!(r.ok() && r.issues.is_empty(), "{:?}", r.issues);
        assert!(t.is_dark());
    }
}

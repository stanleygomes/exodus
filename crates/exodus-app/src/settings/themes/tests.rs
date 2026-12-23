//! Leitura, catálogo e contraste dos temas.

use super::*;

#[test]
fn le_tema_do_ghostty_e_ignora_o_resto() {
    let text = "# comentário\nbackground = 1d1f21\nforeground = #c5c8c6\n\
                cursor-color = #aabbcc\nselection-background = 373b41\n\
                palette = 0=#1d1f21\npalette = 9=cc6666\npalette = lixo\n";
    let t = TermTheme::parse_ghostty("Tomorrow Night", text).unwrap();
    assert_eq!(t.background, Rgb::new(0x1d, 0x1f, 0x21));
    assert_eq!(t.foreground, Rgb::new(0xc5, 0xc8, 0xc6));
    assert_eq!(t.cursor, Some(Rgb::new(0xaa, 0xbb, 0xcc)));
    assert_eq!(t.color(9), Some(Rgb::new(0xcc, 0x66, 0x66)));
    assert_eq!(t.palette.len(), 2);
    assert!(t.is_dark() && t.imported);
    assert!(TermTheme::parse_ghostty("x", "font-size = 12\n").is_none());
    // Casca: as chaves exodus-*; o cartão segue o fundo se não disser.
    assert_eq!(t.chrome.card, Some(0x1d_1f21));
    let t =
        TermTheme::parse_ghostty("y", "background = #000000\nexodus-sidebar = #272a32\n").unwrap();
    assert_eq!(t.chrome.sidebar, Some(0x27_2a32));
}

#[test]
fn embutidos_um_claro_e_um_escuro_com_contraste() {
    let (dark, light) = (exodus_dark(), exodus_light());
    assert!(dark.is_dark() && !light.is_dark() && slate().is_dark());
    assert!(noemi().is_dark() && !noemi_light().is_dark());
    for t in [
        dark,
        light,
        slate(),
        noemi(),
        noemi_light(),
        dracula(),
        monokai(),
        catppuccin(),
        catppuccin_light(),
    ] {
        let bg = to_u32(t.background);
        let ratio = crate::app::theme::contrast(to_u32(t.foreground), bg);
        assert!(ratio >= 7.0, "{}: texto {ratio:.2}", t.name);
        // As cores normais (1–6) leem como texto sobre o fundo.
        for i in 1..=6 {
            let c = to_u32(t.color(i).unwrap());
            let r = crate::app::theme::contrast(c, bg);
            assert!(r >= 4.5, "{} cor {i}: {r:.2}", t.name);
        }
    }
}

#[test]
fn catalogo_le_a_pasta_e_resolve_nome_desconhecido() {
    let dir = std::env::temp_dir().join(format!("exodus-themes-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("Paper"),
        "background = #ffffff\nforeground = #111111\n",
    )
    .unwrap();
    std::fs::write(dir.join("notas.txt"), "nada aqui\n").unwrap();
    std::fs::write(dir.join(DARK), "background = #ff0000\n").unwrap();
    let c = Catalog::load(&dir);
    std::fs::remove_dir_all(&dir).unwrap();
    let names: Vec<&str> = c.all().iter().map(|t| t.name.as_str()).collect();
    assert_eq!(
        names,
        [
            DARK,
            LIGHT,
            SLATE,
            NOEMI,
            NOEMI_LIGHT,
            DRACULA,
            MONOKAI,
            CATPPUCCIN,
            CATPPUCCIN_LIGHT,
            "Paper"
        ]
    );
    assert_eq!(
        c.resolve(DARK, true),
        exodus_dark(),
        "embutido não é trocado"
    );
    assert_eq!(c.by_darkness(false).count(), 4);
    assert_eq!(c.by_darkness(true).count(), 6);
    assert_eq!(c.resolve("Sumiu", false), exodus_light());
    assert_eq!(c.resolve("Paper", true).name, "Paper");
}

#[test]
fn casca_do_slate_tem_contraste() {
    let c = slate().chrome;
    let (text, dim) = (c.text.unwrap(), c.text_dim.unwrap());
    for bg in [c.sidebar, c.selected, c.card].map(Option::unwrap) {
        let contrast = crate::app::theme::contrast;
        assert!(contrast(text, bg) >= 7.0, "texto sobre {bg:06x}");
        assert!(contrast(dim, bg) >= 4.5, "secundário sobre {bg:06x}");
    }
}

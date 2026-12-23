//! Cor fixa fora do tema (dono, 2026-12-23): um tema é só tokens. Toda cor
//! hex no código do app ou é um token de `app::theme` (que o tema troca),
//! ou um véu/sombra branco ou preto, ou uma cor de sinal (status, diff,
//! grafo do Git), fixa de propósito. O resto, como o hover azul que não
//! acompanhava o destaque do Monokai, falha aqui. Uma exceção pensada leva
//! `// no-theme: motivo` na linha.

use std::path::{Path, PathBuf};

/// Onde as cores são definidas (tokens e temas) ou são de marca (ícones).
const EXEMPT: &[&str] = &[
    "app/theme.rs",
    "app/theme/",
    "settings/themes",
    "icons.rs",
    "workspace/icons.rs",
    "app/badge.rs",
];

/// Tokens da casca (`0xRRGGBB`): o tema troca (`app::theme::chrome`).
const TOKENS: &[u32] = &[
    0x16_171b, // WINDOW_BG
    0x10_1114, // CARD_BG
    0x20_2126, // FLOAT_TINT
    0xe6_e6e8, // TEXT
    0x3b_82f6, // ACCENT
    0x25_63eb, // ACCENT_HOVER
    0x1c_1d22, // FIELD_BG
];

/// Cores de sinal: iguais em qualquer tema (o modo claro escurece).
const SIGNALS: &[u32] = &[
    0xef_4444, 0xf8_7171, 0xff_b4b4, 0xdc_2626, 0xe8_4a3f, 0x3a_1616, // vermelhos
    0x22_c55e, 0x4a_de80, 0x34_d399, 0xa3_e635, // verdes
    0xf5_9e0b, 0xfb_bf24, 0xfa_cc15, 0xfb_923c, 0x3a_2810, // âmbar e laranja
    0x60_a5fa, 0xf4_72b6, 0xa7_8bfa, 0x22_d3ee, // grafo do Git
];

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// As cores `0xRRGGBB` de uma linha (literais de 6 ou 8 dígitos hex).
fn colors(line: &str) -> Vec<u32> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some(i) = rest.find("0x") {
        rest = &rest[i + 2..];
        let lit: String = rest
            .chars()
            .take_while(|c| c.is_ascii_hexdigit() || *c == '_')
            .collect();
        let hex: String = lit.chars().filter(|c| *c != '_').collect();
        let v = u32::from_str_radix(&hex, 16).unwrap_or(0);
        match hex.len() {
            6 => out.push(v),
            8 => out.push(v >> 8),
            _ => {}
        }
    }
    out
}

fn allowed(rgb: u32) -> bool {
    rgb == 0 || rgb == 0xff_ffff || TOKENS.contains(&rgb) || SIGNALS.contains(&rgb)
}

/// As cores fixas de um arquivo, até o `#[cfg(test)]`.
fn offenders(rel: &str, text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let code = line.trim_start();
        if code.starts_with("#[cfg(test)]") {
            break;
        }
        if code.starts_with("//") || line.contains("// no-theme:") {
            continue;
        }
        for rgb in colors(line).into_iter().filter(|c| !allowed(*c)) {
            out.push(format!("{rel}:{}: #{rgb:06x}", n + 1));
        }
    }
    out
}

#[test]
fn nenhuma_cor_fixa_fora_do_tema() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    let mut bad = Vec::new();
    for path in files {
        let rel = path
            .strip_prefix(&src)
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let name = path.file_name().unwrap().to_string_lossy();
        if EXEMPT.iter().any(|e| rel.starts_with(e)) || name.starts_with("tests") {
            continue;
        }
        bad.extend(offenders(&rel, &std::fs::read_to_string(&path).unwrap()));
    }
    assert!(
        bad.is_empty(),
        "cor fixa fora do tema (use um token de app::theme, uma cor de \
         sinal ou `// no-theme: motivo`):\n{}",
        bad.join("\n")
    );
}

#[test]
fn o_detector_acha_o_hover_fixo() {
    let sample = ".hover(|s| s.bg(c(0x2563_ebff)))\n.bg(c(0x1234_56ff))\n";
    assert_eq!(offenders("x.rs", sample), ["x.rs:2: #123456"]);
    assert!(offenders("x.rs", "let v = 0x1234_56; // no-theme: teste").is_empty());
    assert!(
        offenders("x.rs", "s.bg(color(0xffff_ff14))").is_empty(),
        "véu"
    );
}

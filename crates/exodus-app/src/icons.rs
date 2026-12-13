//! Os glifos do Simple Icons (SVG, `assets/simple-icons/`, licenças em
//! `LICENSE.md` de lá) dos ícones que `exodus_core::detect` devolve.
//!
//! Os bytes vão no binário (`include_bytes!`); o GPUI só rasteriza um
//! glifo quando ele aparece na tela (e guarda no atlas), então ícone que
//! nunca aparece não custa nada. Marca share-alike ou fora do Simple Icons
//! vem do Devicon (MIT, `assets/devicon/`); sem nenhum dos dois, fica a
//! sigla de `workspace::icons::glyph`.

macro_rules! svg {
    ($slug:literal) => {
        include_bytes!(concat!("../assets/simple-icons/", $slug, ".svg"))
    };
}

/// Glifo do Devicon (MIT, `assets/devicon/`): marcas cujo Simple Icons é
/// share-alike ou não existe.
macro_rules! devicon {
    ($slug:literal) => {
        include_bytes!(concat!("../assets/devicon/", $slug, ".svg"))
    };
}

/// `(id do detect, cor do Simple Icons, SVG)`.
const SVGS: &[(&str, u32, &[u8])] = &[
    ("agent.claude", 0xD97757, svg!("claude")),
    ("agent.gemini", 0x8E75B2, svg!("googlegemini")),
    ("agent.opencode", 0x000000, svg!("opencode")),
    ("agent.cursor", 0x000000, svg!("cursor")),
    ("agent.copilot", 0x000000, svg!("githubcopilot")),
    ("agent.qwen", 0x6950EF, svg!("qwen")),
    ("agent.kimi", 0x000000, svg!("kimi")),
    ("agent.cline", 0x18181B, svg!("cline")),
    ("lang.node", 0x5FA04E, svg!("nodedotjs")),
    ("lang.bun", 0x000000, svg!("bun")),
    ("lang.deno", 0x000000, svg!("deno")),
    ("lang.python", 0x3776AB, svg!("python")),
    ("lang.java", 0x000000, svg!("openjdk")),
    ("lang.kotlin", 0x7F52FF, svg!("kotlin")),
    ("lang.go", 0x00ADD8, svg!("go")),
    ("lang.dotnet", 0x512BD4, svg!("dotnet")),
    ("lang.elixir", 0x8847B9, svg!("elixir")),
    ("lang.erlang", 0xA90533, svg!("erlang")),
    ("lang.dart", 0x0175C2, svg!("dart")),
    ("lang.swift", 0xF05138, svg!("swift")),
    ("lang.lua", 0x000080, svg!("lua")),
    ("lang.c", 0xA8B9CC, svg!("c")),
    ("lang.cpp", 0x00599C, svg!("cplusplus")),
    ("lang.haskell", 0x5D4F85, svg!("haskell")),
    ("lang.ocaml", 0xEC6813, svg!("ocaml")),
    ("lang.scala", 0xDC322F, svg!("scala")),
    ("lang.julia", 0x9558B2, svg!("julia")),
    ("lang.perl", 0x0073A1, svg!("perl")),
    ("lang.crystal", 0x000000, svg!("crystal")),
    ("lang.nim", 0xFFE953, svg!("nim")),
    ("lang.gleam", 0xFFAFF3, svg!("gleam")),
    ("lang.javascript", 0xF7DF1E, svg!("javascript")),
    ("lang.typescript", 0x3178C6, svg!("typescript")),
    ("lang.bash", 0x4EAA25, svg!("gnubash")),
    ("file.json", 0x000000, svg!("json")),
    ("file.yaml", 0xCB171E, svg!("yaml")),
    ("file.toml", 0x9C4121, svg!("toml")),
    ("file.markdown", 0x000000, svg!("markdown")),
    ("file.html", 0xE34F26, svg!("html5")),
    ("file.css", 0x663399, svg!("css")),
    ("file.sql", 0x4169E1, svg!("postgresql")),
    ("tool.docker", 0x6172FF, svg!("docker")),
    ("tool.vim", 0x019733, svg!("vim")),
    ("tool.git", 0xF03C2E, svg!("git")),
    ("tool.terraform", 0x844FBA, svg!("terraform")),
    ("tool.kubernetes", 0x326CE5, svg!("kubernetes")),
    ("tool.helm", 0x0F1689, svg!("helm")),
    ("tool.cmake", 0x064F8C, svg!("cmake")),
    ("tool.nix", 0x5277C3, svg!("nixos")),
    ("tool.postgres", 0x4169E1, svg!("postgresql")),
    ("tool.mysql", 0x4479A1, svg!("mysql")),
    ("tool.redis", 0xFF4438, svg!("redis")),
    ("tool.sqlite", 0x003B57, svg!("sqlite")),
    ("tool.mongodb", 0x47A248, svg!("mongodb")),
    ("fw.nextjs", 0x000000, svg!("nextdotjs")),
    ("fw.vite", 0x9135FF, svg!("vite")),
    ("fw.nest", 0xE0234E, svg!("nestjs")),
    ("fw.angular", 0x0F0F11, svg!("angular")),
    ("fw.nuxt", 0x00DC82, svg!("nuxt")),
    ("fw.astro", 0xBC52EE, svg!("astro")),
    ("fw.svelte", 0xFF3E00, svg!("svelte")),
    ("fw.laravel", 0xFF2D20, svg!("laravel")),
    ("fw.flutter", 0x02569B, svg!("flutter")),
    ("lang.rust", 0x000000, devicon!("rust")),
    ("lang.php", 0x777BB4, devicon!("php")),
    ("lang.ruby", 0xCC342D, devicon!("ruby")),
    ("lang.r", 0x276DC3, devicon!("r")),
    ("lang.zig", 0xF7A41D, devicon!("zig")),
    ("tool.neovim", 0x57A143, devicon!("neovim")),
    ("agent.codex", 0x412991, devicon!("codex")),
    ("agent.antigravity", 0x4285F4, devicon!("antigravity")),
];

/// O SVG (um desenho só, sem cor) do ícone `id`, se houver.
#[must_use]
pub fn svg(id: &str) -> Option<&'static [u8]> {
    SVGS.iter().find(|(i, _, _)| *i == id).map(|(_, _, s)| *s)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ids do detect que ficam na sigla, e por quê.
    const NO_SVG: &[&str] = &[
        // Genérico e texto puro: desenho nosso.
        "terminal",
        "file.text",
        // Fora do Simple Icons 16.41 e do Devicon 2.18.
        "agent.grok",
        "agent.aider",
        "agent.amp",
        "agent.crush",
        "agent.goose",
        "agent.droid",
        "agent.kiro",
        "tool.ssh",
    ];

    #[test]
    fn todo_id_do_detect_tem_svg_ou_fica_na_sigla() {
        for id in exodus_core::detect::all_ids() {
            assert!(
                svg(id).is_some() != NO_SVG.contains(&id),
                "{id}: SVG e lista de sem-SVG não batem"
            );
        }
        for (id, _, _) in SVGS {
            assert!(
                exodus_core::detect::all_ids().any(|i| i == *id),
                "{id} não existe no detect"
            );
        }
    }

    #[test]
    fn cor_do_core_e_a_do_simple_icons() {
        for (id, hex, _) in SVGS {
            assert_eq!(exodus_core::detect::color_of(id), Some(*hex), "{id}");
        }
    }

    #[test]
    fn svgs_sao_quadrados_com_um_path() {
        for (id, _, bytes) in SVGS {
            let text = std::str::from_utf8(bytes).unwrap_or_default();
            let square = ["viewBox=\"0 0 24 24\"", "viewBox=\"0 0 128 128\""];
            assert!(
                text.starts_with("<svg") && square.iter().any(|v| text.contains(v)),
                "{id}"
            );
            assert!(!text.contains("fill="), "{id}");
            assert_eq!(text.matches("<path").count(), 1, "{id}");
        }
    }
}

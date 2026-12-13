//! Icon ids and brand colors.
//!
//! Colors follow Simple Icons 16.41 (<https://simpleicons.org>, data under
//! CC0); `java` uses OpenJDK and `sql` uses PostgreSQL. Ids Simple Icons does
//! not have (Codex, Antigravity, Grok, Amp, Aider, Crush, Goose, Droid, Kiro,
//! ssh, plain text) keep the brand's own color. Only ids and colors live
//! here; the app embeds the SVG glyphs.
//! A color is `0xRRGGBB`.

/// Id of the generic terminal icon (`>_`).
pub const TERMINAL: &str = "terminal";

/// Color of the generic terminal icon (dark gray background).
pub const TERMINAL_COLOR: u32 = 0x2B2B2B;

/// `(icon id, brand color)` for every icon the detector can return.
const ICONS: &[(&str, u32)] = &[
    (TERMINAL, TERMINAL_COLOR),
    // Agents.
    ("agent.claude", 0xD97757),
    ("agent.codex", 0x412991),
    ("agent.gemini", 0x8E75B2),
    ("agent.antigravity", 0x4285F4),
    ("agent.grok", 0x000000),
    ("agent.aider", 0x14B814),
    ("agent.opencode", 0x000000),
    ("agent.cursor", 0x000000),
    ("agent.copilot", 0x000000),
    ("agent.amp", 0xF34E3F),
    ("agent.crush", 0xFF5F87),
    ("agent.goose", 0x000000),
    ("agent.qwen", 0x6950EF),
    ("agent.kimi", 0x000000),
    ("agent.droid", 0xEE6018),
    ("agent.kiro", 0x9046FF),
    ("agent.cline", 0x18181B),
    // Languages, runtimes and tools.
    ("lang.node", 0x5FA04E),
    ("lang.bun", 0x000000),
    ("lang.deno", 0x000000),
    ("lang.python", 0x3776AB),
    ("lang.php", 0x777BB4),
    ("lang.java", 0x000000),
    ("lang.kotlin", 0x7F52FF),
    ("lang.go", 0x00ADD8),
    ("lang.rust", 0x000000),
    ("lang.ruby", 0xCC342D),
    ("lang.dotnet", 0x512BD4),
    ("lang.elixir", 0x8847B9),
    ("lang.erlang", 0xA90533),
    ("lang.dart", 0x0175C2),
    ("lang.swift", 0xF05138),
    ("lang.zig", 0xF7A41D),
    ("lang.lua", 0x000080),
    ("lang.c", 0xA8B9CC),
    ("lang.cpp", 0x00599C),
    ("lang.haskell", 0x5D4F85),
    ("lang.ocaml", 0xEC6813),
    ("lang.scala", 0xDC322F),
    ("lang.julia", 0x9558B2),
    ("lang.perl", 0x0073A1),
    ("lang.r", 0x276DC3),
    ("lang.crystal", 0x000000),
    ("lang.nim", 0xFFE953),
    ("lang.gleam", 0xFFAFF3),
    // File types (editor tabs).
    ("lang.javascript", 0xF7DF1E),
    ("lang.typescript", 0x3178C6),
    ("lang.bash", 0x4EAA25),
    ("file.json", 0x000000),
    ("file.yaml", 0xCB171E),
    ("file.toml", 0x9C4121),
    ("file.markdown", 0x000000),
    ("file.html", 0xE34F26),
    ("file.css", 0x663399),
    ("file.sql", 0x4169E1),
    ("file.text", 0x6B7280),
    ("tool.docker", 0x6172FF),
    ("tool.vim", 0x019733),
    ("tool.neovim", 0x57A143),
    ("tool.ssh", 0x4E4E4E),
    ("tool.git", 0xF03C2E),
    ("tool.terraform", 0x844FBA),
    ("tool.kubernetes", 0x326CE5),
    ("tool.helm", 0x0F1689),
    ("tool.cmake", 0x064F8C),
    ("tool.nix", 0x5277C3),
    ("tool.postgres", 0x4169E1),
    ("tool.mysql", 0x4479A1),
    ("tool.redis", 0xFF4438),
    ("tool.sqlite", 0x003B57),
    ("tool.mongodb", 0x47A248),
    // Frameworks (they win over their language).
    ("fw.nextjs", 0x000000),
    ("fw.vite", 0x9135FF),
    ("fw.nest", 0xE0234E),
    ("fw.angular", 0x0F0F11),
    ("fw.nuxt", 0x00DC82),
    ("fw.astro", 0xBC52EE),
    ("fw.svelte", 0xFF3E00),
    ("fw.laravel", 0xFF2D20),
    ("fw.flutter", 0x02569B),
];

/// Brand color (`0xRRGGBB`) of an icon id, if known.
pub fn color_of(icon: &str) -> Option<u32> {
    ICONS.iter().find(|(id, _)| *id == icon).map(|(_, c)| *c)
}

/// Every icon id the detector can return.
pub fn all_ids() -> impl Iterator<Item = &'static str> {
    ICONS.iter().map(|(id, _)| *id)
}

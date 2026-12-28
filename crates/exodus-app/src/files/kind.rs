//! O ícone de cada linha da aba Arquivos, sem GPUI (dono, 2026-12-28: o
//! mesmo pack da lateral, não um pack de ícones à parte). Arquivo de
//! marca conhecida usa o glifo do Simple Icons/Devicon (ids do
//! `exodus_core::detect`, os mesmos das abas do editor); o resto (pasta,
//! imagem, arquivo compactado, texto) é desenho nosso em `assets/ui/`.

use std::path::Path;

use crate::editor::lang::{Lang, PLAIN_ICON};

/// O que a linha desenha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Pasta (na cor de destaque do tema).
    Folder,
    /// Glifo de marca: id do `exodus_core::detect`.
    Brand(&'static str),
    /// Imagem.
    Image,
    /// Arquivo compactado ou pacote.
    Archive,
    /// Qualquer outro arquivo.
    File,
}

/// Nomes fixos (minúsculos) com marca.
const NAMES: &[(&str, &str)] = &[
    (".gitignore", "tool.git"),
    (".gitattributes", "tool.git"),
    (".gitmodules", "tool.git"),
    (".gitconfig", "tool.git"),
    ("cargo.toml", "lang.rust"),
    ("cargo.lock", "lang.rust"),
    ("rust-toolchain.toml", "lang.rust"),
    ("package.json", "lang.node"),
    ("package-lock.json", "lang.node"),
    (".nvmrc", "lang.node"),
    ("bun.lock", "lang.bun"),
    ("bun.lockb", "lang.bun"),
    ("deno.json", "lang.deno"),
    ("go.mod", "lang.go"),
    ("go.sum", "lang.go"),
    ("compose.yaml", "tool.docker"),
    ("compose.yml", "tool.docker"),
    ("docker-compose.yaml", "tool.docker"),
    ("docker-compose.yml", "tool.docker"),
    (".dockerignore", "tool.docker"),
    ("cmakelists.txt", "tool.cmake"),
    ("gemfile", "lang.ruby"),
    ("requirements.txt", "lang.python"),
    ("pyproject.toml", "lang.python"),
    (".vimrc", "tool.vim"),
    ("claude.md", "agent.claude"),
    ("gemini.md", "agent.gemini"),
];

/// Extensões (minúsculas, sem o ponto) que o editor não realça mas o
/// pack tem.
const EXTENSIONS: &[(&str, &str)] = &[
    ("kt", "lang.kotlin"),
    ("kts", "lang.kotlin"),
    ("rb", "lang.ruby"),
    ("ex", "lang.elixir"),
    ("exs", "lang.elixir"),
    ("erl", "lang.erlang"),
    ("dart", "lang.dart"),
    ("swift", "lang.swift"),
    ("lua", "lang.lua"),
    ("zig", "lang.zig"),
    ("hs", "lang.haskell"),
    ("ml", "lang.ocaml"),
    ("scala", "lang.scala"),
    ("jl", "lang.julia"),
    ("pl", "lang.perl"),
    ("r", "lang.r"),
    ("cr", "lang.crystal"),
    ("nim", "lang.nim"),
    ("gleam", "lang.gleam"),
    ("cs", "lang.dotnet"),
    ("csproj", "lang.dotnet"),
    ("fish", "lang.bash"),
    ("scss", "file.css"),
    ("sass", "file.css"),
    ("less", "file.css"),
    ("mdx", "file.markdown"),
    ("tf", "tool.terraform"),
    ("tfvars", "tool.terraform"),
    ("nix", "tool.nix"),
    ("vim", "tool.vim"),
    ("db", "tool.sqlite"),
    ("sqlite", "tool.sqlite"),
    ("sqlite3", "tool.sqlite"),
    ("svelte", "fw.svelte"),
    ("astro", "fw.astro"),
    ("vue", "fw.nuxt"),
];

const IMAGES: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "ico", "avif", "tif", "tiff", "heic", "cr3",
    "raw",
];

const ARCHIVES: &[&str] = &[
    "zip", "tar", "gz", "tgz", "bz2", "xz", "zst", "7z", "rar", "deb", "rpm", "jar", "appimage",
];

/// O ícone de `path` (`dir`: é pasta).
#[must_use]
pub fn of(path: &Path, dir: bool) -> Kind {
    if dir {
        return Kind::Folder;
    }
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if let Some((_, id)) = NAMES.iter().find(|(n, _)| *n == name) {
        return Kind::Brand(id);
    }
    if let Some(lang) = Lang::of_path(path).filter(|l| l.icon() != PLAIN_ICON) {
        return Kind::Brand(lang.icon());
    }
    let ext = name.rsplit_once('.').map_or("", |(_, e)| e);
    if let Some((_, id)) = EXTENSIONS.iter().find(|(e, _)| *e == ext) {
        Kind::Brand(id)
    } else if IMAGES.contains(&ext) {
        Kind::Image
    } else if ARCHIVES.contains(&ext) {
        Kind::Archive
    } else {
        Kind::File
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(name: &str) -> Kind {
        of(Path::new(name), false)
    }

    #[test]
    fn marca_pelo_nome_pela_linguagem_e_pela_extensao() {
        assert_eq!(of(Path::new("src"), true), Kind::Folder);
        assert_eq!(kind("Cargo.toml"), Kind::Brand("lang.rust"));
        assert_eq!(kind("other.toml"), Kind::Brand("file.toml"));
        assert_eq!(kind("main.rs"), Kind::Brand("lang.rust"));
        assert_eq!(kind(".gitignore"), Kind::Brand("tool.git"));
        assert_eq!(kind("app.KT"), Kind::Brand("lang.kotlin"));
        assert_eq!(kind("logo.PNG"), Kind::Image);
        assert_eq!(kind("dist.tar.gz"), Kind::Archive);
        assert_eq!(kind("LICENSE"), Kind::File);
        assert_eq!(kind("notes.txt"), Kind::File);
    }

    #[test]
    fn toda_marca_tem_glifo() {
        let ids = NAMES.iter().chain(EXTENSIONS).map(|(_, id)| *id);
        let langs = Lang::ALL
            .iter()
            .map(|l| l.icon())
            .filter(|i| *i != PLAIN_ICON);
        for id in ids.chain(langs) {
            assert!(crate::icons::svg(id).is_some(), "{id} sem SVG");
            assert!(exodus_core::detect::color_of(id).is_some(), "{id} sem cor");
        }
    }
}

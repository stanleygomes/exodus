//! Folder technology rules.
//!
//! Ported as data from the module configs of Starship
//! (<https://github.com/starship/starship>, ISC license, Copyright (c)
//! Starship Contributors): `detect_files`, `detect_extensions` and
//! `detect_folders`. Frameworks come first so they win over the language,
//! and the first rule that matches wins. File patterns accept one `*`
//! (`vite.config.*`).

/// One directory entry as `list_dir` reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirItem {
    /// Entry name.
    pub name: String,
    /// True for directories.
    pub is_dir: bool,
}

impl DirItem {
    /// A file entry.
    pub fn file(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            is_dir: false,
        }
    }

    /// A directory entry.
    pub fn dir(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            is_dir: true,
        }
    }
}

struct Rule {
    icon: &'static str,
    files: &'static [&'static str],
    exts: &'static [&'static str],
    dirs: &'static [&'static str],
}

const fn r(
    icon: &'static str,
    files: &'static [&'static str],
    exts: &'static [&'static str],
    dirs: &'static [&'static str],
) -> Rule {
    Rule {
        icon,
        files,
        exts,
        dirs,
    }
}

#[rustfmt::skip]
const RULES: &[Rule] = &[
    r("fw.laravel", &["artisan"], &[], &[]),
    r("fw.nextjs", &["next.config.*"], &[], &[".next"]),
    r("fw.nuxt", &["nuxt.config.*"], &[], &[".nuxt"]),
    r("fw.astro", &["astro.config.*"], &[], &[".astro"]),
    r("fw.svelte", &["svelte.config.*"], &[], &[".svelte-kit"]),
    r("fw.nest", &["nest-cli.json", ".nest-cli.json"], &[], &[]),
    r("fw.angular", &["angular.json", ".angular-cli.json"], &[], &[]),
    r("fw.vite", &["vite.config.*"], &[], &[]),
    r("lang.bun", &["bun.lock", "bun.lockb", "bunfig.toml"], &[], &[]),
    r("lang.deno", &["deno.json", "deno.jsonc", "deno.lock"], &[], &[]),
    r("lang.node", &["package.json", ".node-version", ".nvmrc"], &["js", "mjs", "cjs", "ts", "mts", "cts"], &["node_modules"]),
    r("lang.rust", &["Cargo.toml"], &["rs"], &[]),
    r("lang.go", &["go.mod", "go.sum", "go.work", "glide.yaml", "Gopkg.yml", "Gopkg.lock", ".go-version"], &["go"], &["Godeps"]),
    r("lang.python", &["pyproject.toml", "requirements.txt", "Pipfile", "setup.py", "tox.ini", "pixi.toml", ".python-version"], &["py", "ipynb"], &[]),
    r("lang.php", &["composer.json", ".php-version"], &["php"], &[]),
    r("lang.kotlin", &[], &["kt", "kts"], &[]),
    r("lang.scala", &["build.sbt", ".scalaenv", ".sbtenv"], &["sbt", "scala"], &[]),
    r("lang.java", &["pom.xml", "build.gradle", "build.gradle.kts", "settings.gradle", ".java-version", "project.clj", ".sdkmanrc"], &["java", "class", "jar", "gradle", "clj", "cljc"], &[]),
    r("lang.ruby", &["Gemfile", ".ruby-version"], &["rb"], &[]),
    r("lang.dotnet", &["global.json", "project.json", "Directory.Build.props", "Directory.Build.targets", "Packages.props"], &["csproj", "fsproj", "xproj", "sln", "slnx"], &[]),
    r("lang.elixir", &["mix.exs"], &[], &[]),
    r("lang.erlang", &["rebar.config", "erlang.mk"], &[], &[]),
    r("fw.flutter", &["pubspec.yaml", "pubspec.yml", "pubspec.lock"], &[], &[".dart_tool"]),
    r("lang.dart", &[], &["dart"], &[]),
    r("lang.swift", &["Package.swift"], &["swift"], &[]),
    r("lang.zig", &["build.zig"], &["zig"], &[]),
    r("lang.lua", &[".lua-version"], &["lua"], &["lua"]),
    r("tool.cmake", &["CMakeLists.txt", "CMakeCache.txt"], &[], &[]),
    r("lang.cpp", &[], &["cpp", "cc", "cxx", "hpp", "hxx"], &[]),
    r("lang.c", &[], &["c", "h"], &[]),
    r("lang.haskell", &["stack.yaml", "cabal.project"], &["hs", "cabal", "hs-boot"], &[]),
    r("lang.ocaml", &["dune", "dune-project", "jbuild", "opam"], &["ml", "mli", "re", "rei"], &["_opam"]),
    r("lang.julia", &["Project.toml", "Manifest.toml"], &["jl"], &[]),
    r("lang.perl", &["Makefile.PL", "Build.PL", "cpanfile", "META.json", "META.yml", ".perl-version"], &["pl", "pm", "pod"], &[]),
    r("lang.r", &["DESCRIPTION"], &["R", "Rd", "Rmd", "Rproj", "Rsx"], &[".Rproj.user"]),
    r("lang.crystal", &["shard.yml"], &["cr"], &[]),
    r("lang.nim", &["nim.cfg"], &["nim", "nims", "nimble"], &[]),
    r("lang.gleam", &["gleam.toml"], &["gleam"], &[]),
    r("tool.nix", &["flake.nix", "shell.nix", "default.nix"], &["nix"], &[]),
    r("tool.helm", &["helmfile.yaml", "Chart.yaml"], &[], &[]),
    r("tool.terraform", &[], &["tf", "tfplan", "tfstate"], &[".terraform"]),
    r("tool.docker", &["docker-compose.yml", "docker-compose.yaml", "compose.yml", "compose.yaml", "Dockerfile"], &[], &[]),
];

/// Icon of the first rule that matches the folder listing, if any.
pub fn match_folder(items: &[DirItem]) -> Option<&'static str> {
    RULES
        .iter()
        .find(|rule| rule_matches(rule, items))
        .map(|rule| rule.icon)
}

fn rule_matches(rule: &Rule, items: &[DirItem]) -> bool {
    items.iter().any(|item| {
        if item.is_dir {
            rule.dirs.contains(&item.name.as_str())
        } else {
            rule.files.iter().any(|p| glob(p, &item.name)) || has_ext(&item.name, rule.exts)
        }
    })
}

fn has_ext(name: &str, exts: &[&str]) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(stem, ext)| !stem.is_empty() && exts.contains(&ext))
}

fn glob(pattern: &str, name: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == name,
        Some((pre, post)) => {
            name.len() >= pre.len() + post.len() && name.starts_with(pre) && name.ends_with(post)
        }
    }
}

/// Every icon id the folder rules can return.
#[cfg(test)]
pub(super) fn referenced_icons() -> Vec<&'static str> {
    RULES.iter().map(|r| r.icon).collect()
}

//! Regras de estrutura do QUALITY.md checadas por máquina:
//! arquivo `.rs` com no máximo 400 linhas e dependências que só descem
//! (`app -> cli, core, term, proto`; `cli -> core`; `core -> proto`;
//! `proto` e `term` não se conhecem; `core` e `cli` não veem GPUI nem o
//! motor de terminal).

// Crate só de teste: falhar com panic é o comportamento esperado aqui, e o
// `allow-*-in-tests` do clippy não cobre as funções auxiliares.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::process::Command;

const MAX_LINES: usize = 400;

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_dir() {
            if name != "target" && !name.starts_with('.') {
                rust_files(&path, out);
            }
        } else if name.ends_with(".rs") {
            out.push(path);
        }
    }
}

#[test]
fn arquivos_rs_tem_no_maximo_400_linhas() {
    let root = workspace_root();
    let mut files = Vec::new();
    rust_files(&root, &mut files);
    assert!(!files.is_empty());
    let too_big: Vec<String> = files
        .iter()
        .filter_map(|file| {
            let lines = std::fs::read_to_string(file).unwrap().lines().count();
            (lines > MAX_LINES).then(|| format!("{} ({lines} linhas)", file.display()))
        })
        .collect();
    assert!(
        too_big.is_empty(),
        "arquivo > {MAX_LINES} linhas: {too_big:?}"
    );
}

/// Nomes das dependências declaradas de cada pacote do workspace.
fn workspace_deps() -> Vec<(String, Vec<String>)> {
    let output = Command::new(env!("CARGO"))
        .args(["metadata", "--format-version", "1", "--no-deps"])
        .current_dir(workspace_root())
        .output()
        .unwrap();
    assert!(output.status.success(), "cargo metadata falhou");
    let meta: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let as_str = |v: &serde_json::Value| v.as_str().unwrap().to_owned();
    meta["packages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            let deps = p["dependencies"].as_array().unwrap();
            (
                as_str(&p["name"]),
                deps.iter().map(|d| as_str(&d["name"])).collect(),
            )
        })
        .collect()
}

#[test]
fn dependencias_so_descem() {
    let packages = workspace_deps();
    let names: Vec<&str> = packages.iter().map(|(n, _)| n.as_str()).collect();
    for expected in [
        "exodus-proto",
        "exodus-term",
        "exodus-core",
        "exodus-cli",
        "exodus-app",
    ] {
        assert!(names.contains(&expected), "falta o pacote {expected}");
    }
    let banned: &[(&str, &[&str])] = &[
        (
            "exodus-proto",
            &["exodus-term", "exodus-core", "exodus-cli", "exodus-app"],
        ),
        (
            "exodus-term",
            &["exodus-proto", "exodus-core", "exodus-cli", "exodus-app"],
        ),
        (
            "exodus-core",
            &[
                "exodus-term",
                "exodus-cli",
                "exodus-app",
                "gpui",
                "gpui_platform",
            ],
        ),
        (
            "exodus-cli",
            &["exodus-term", "exodus-app", "gpui", "gpui_platform"],
        ),
    ];
    for (crate_name, forbidden) in banned {
        let (_, deps) = packages.iter().find(|(n, _)| n == crate_name).unwrap();
        for dep in *forbidden {
            assert!(
                !deps.iter().any(|d| d == dep),
                "{crate_name} não pode depender de {dep}"
            );
        }
    }
}

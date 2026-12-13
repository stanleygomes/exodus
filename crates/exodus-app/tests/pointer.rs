//! Regra do cursor (DESIGN.md "Cursor"), checada por análise simples do
//! código: clique de ação usa `on_press` (que põe a mãozinha), nunca
//! `.on_click(` solto; e todo `.on_mouse_down(` que age tem um cursor na
//! mesma cadeia (`cursor_pointer`, `.cursor(`) ou só segura o clique
//! (`stop_propagation`). Exceção explícita: comentário `// no-pointer:`
//! com o motivo na linha de cima.

#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::{Path, PathBuf};

/// Quantas linhas acima o cursor da mesma cadeia pode estar.
const CHAIN: usize = 15;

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

/// A linha de cima pede exceção.
fn excused(lines: &[&str], i: usize) -> bool {
    i > 0 && lines[i - 1].trim_start().starts_with("// no-pointer:")
}

/// O `on_mouse_down` da linha `i` tem cursor na cadeia ou só para o
/// clique (`stop_propagation` na mesma linha).
fn mouse_down_ok(lines: &[&str], i: usize) -> bool {
    if lines[i].contains("stop_propagation()") {
        return true;
    }
    lines[i.saturating_sub(CHAIN)..=i]
        .iter()
        .any(|l| l.contains("cursor_pointer()") || l.contains(".cursor("))
}

/// Problemas do arquivo: `caminho:linha: motivo`.
fn problems(path: &Path, text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let code = line.split("//").next().unwrap_or("");
        let bad = if code.contains(".on_click(") {
            Some("use on_press (põe a mãozinha) em vez de on_click")
        } else if code.contains(".on_mouse_down(") && !mouse_down_ok(&lines, i) {
            Some("on_mouse_down de ação sem cursor na cadeia")
        } else {
            None
        };
        if let Some(why) = bad.filter(|_| !excused(&lines, i)) {
            out.push(format!("{}:{}: {why}", path.display(), i + 1));
        }
    }
    out
}

#[test]
fn todo_clique_de_acao_mostra_a_maozinha() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    assert!(!files.is_empty());
    let all: Vec<String> = files
        .iter()
        .filter(|f| !f.ends_with("press.rs"))
        .flat_map(|f| problems(f, &std::fs::read_to_string(f).unwrap()))
        .collect();
    assert!(all.is_empty(), "clique sem mãozinha:\n{}", all.join("\n"));
}

#[test]
fn a_checagem_pega_clique_solto_e_aceita_excecao() {
    let p = Path::new("x.rs");
    assert_eq!(problems(p, "div().id(\"a\").on_click(f)").len(), 1);
    assert!(problems(p, "// no-pointer: fundo\n.on_click(f)").is_empty());
    assert!(problems(p, "div().on_press(f)").is_empty());
    let down = ".on_mouse_down(MouseButton::Left, cx.listener(go))";
    assert_eq!(problems(p, down).len(), 1);
    assert!(problems(p, &format!(".cursor_pointer()\n{down}")).is_empty());
    let stop = ".on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())";
    assert!(problems(p, stop).is_empty());
}

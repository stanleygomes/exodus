//! Hover nunca troca o `display` (`hidden()` ↔ `flex()`): no GPUI 0.3 o
//! hover pode mudar entre o prepaint e o paint do mesmo quadro, e o
//! elemento que passou o prepaint escondido pinta os filhos sem prepaint:
//! o app cai ("must call prepaint before paint"; aconteceu no × da
//! lateral). Use `chrome::show_on_hover` / `chrome::hide_on_hover`.
//! Checagem simples do código: o fecho do `.hover(` ou `.group_hover(`
//! (até 3 linhas) não pode chamar `hidden()`, `flex()`, `block()` nem
//! `grid()`.

#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::{Path, PathBuf};

/// Linhas olhadas a partir do `.hover(` (o fecho pode quebrar linha).
const SPAN: usize = 3;
/// Trocas de `display`.
const DISPLAY: [&str; 4] = [".hidden()", ".flex()", ".block()", ".grid()"];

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

/// O fecho que começa na linha `i` (até fechar o parêntese).
fn closure(lines: &[&str], i: usize) -> String {
    let start = lines[i]
        .find("hover(")
        .map_or(lines[i], |at| &lines[i][at..]);
    let mut text = start.to_owned();
    let mut depth: i32 = 0;
    for (n, line) in std::iter::once(start)
        .chain(lines[i + 1..].iter().take(SPAN).copied())
        .enumerate()
    {
        if n > 0 {
            text.push_str(line);
        }
        depth += line.matches('(').count() as i32 - line.matches(')').count() as i32;
        if depth <= 0 {
            break;
        }
    }
    text
}

fn problems(path: &Path, text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let code = line.split("//").next().unwrap_or("");
        if !(code.contains(".hover(") || code.contains(".group_hover(")) {
            continue;
        }
        let body = closure(&lines, i);
        if DISPLAY.iter().any(|d| body.contains(d)) {
            out.push(format!(
                "{}:{}: hover troca o display",
                path.display(),
                i + 1
            ));
        }
    }
    out
}

#[test]
fn hover_nunca_troca_o_display() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    assert!(!files.is_empty());
    let all: Vec<String> = files
        .iter()
        .flat_map(|f| problems(f, &std::fs::read_to_string(f).unwrap()))
        .collect();
    assert!(
        all.is_empty(),
        "use chrome::show_on_hover:\n{}",
        all.join("\n")
    );
}

#[test]
fn a_checagem_pega_o_padrao_antigo() {
    let p = Path::new("x.rs");
    assert_eq!(
        problems(p, ".hidden()\n.group_hover(g, |st| st.flex())").len(),
        1
    );
    assert_eq!(
        problems(p, ".group_hover(g, |st| {\n  st.hidden()\n})").len(),
        1
    );
    assert!(problems(p, ".group_hover(g, |s| s.max_w(px(0.0)))").is_empty());
    assert!(problems(p, ".hover(|s| s.bg(c))\n.flex()").is_empty());
}

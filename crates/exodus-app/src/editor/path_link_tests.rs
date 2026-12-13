//! Saídas reais de cada ferramenta.

use super::*;

fn chars(s: &str) -> Vec<char> {
    s.chars().collect()
}

/// O caminho achado sob o texto `under` da linha.
fn hit(line: &str, under: &str) -> PathHit {
    let row = chars(line);
    let col = line[..line.find(under).unwrap()].chars().count();
    find_at(&row, col).unwrap_or_else(|| panic!("nada em {line:?}"))
}

fn check(line: &str, under: &str, path: &str, l: Option<u32>, c: Option<u32>) {
    let h = hit(line, under);
    assert_eq!((h.path.as_str(), h.line, h.col), (path, l, c), "{line}");
}

#[test]
fn rustc_e_cargo() {
    check(
        "  --> crates/app/src/main.rs:12:5",
        "main",
        "crates/app/src/main.rs",
        Some(12),
        Some(5),
    );
    check(
        "thread 'main' panicked at src/lib.rs:40:9:",
        "src",
        "src/lib.rs",
        Some(40),
        Some(9),
    );
    check(
        "warning: unused import: `x` src/a.rs:3:1",
        "src",
        "src/a.rs",
        Some(3),
        Some(1),
    );
    let h = hit("  --> src/main.rs:12:5", "src");
    let line: Vec<char> = chars("  --> src/main.rs:12:5");
    assert_eq!(
        line[h.cols.clone()].iter().collect::<String>(),
        "src/main.rs:12:5"
    );
}

#[test]
fn python_pytest_e_traceback() {
    check(
        "  File \"/home/u/proj/app.py\", line 27, in main",
        "app.py",
        "/home/u/proj/app.py",
        Some(27),
        None,
    );
    check(
        "tests/test_api.py:88: AssertionError",
        "tests",
        "tests/test_api.py",
        Some(88),
        None,
    );
    check(
        "FAILED tests/test_api.py::test_login - assert 401 == 200",
        "tests",
        "tests/test_api.py",
        None,
        None,
    );
}

#[test]
fn node_e_typescript() {
    check(
        "    at Object.<anonymous> (/srv/app/index.js:10:15)",
        "/srv",
        "/srv/app/index.js",
        Some(10),
        Some(15),
    );
    check(
        "    at file:///srv/app/main.mjs:3:7",
        "file",
        "/srv/app/main.mjs",
        Some(3),
        Some(7),
    );
    check(
        "src/app.ts(14,3): error TS2322: Type 'string' is not assignable",
        "src",
        "src/app.ts",
        Some(14),
        Some(3),
    );
    check(
        "src/app.ts:14:3 - error TS2322: Type",
        "src",
        "src/app.ts",
        Some(14),
        Some(3),
    );
}

#[test]
fn go_e_gcc() {
    check(
        "./main.go:12:5: undefined: foo",
        "main",
        "./main.go",
        Some(12),
        Some(5),
    );
    check(
        "\t/home/u/x/main.go:23 +0x1d",
        "main",
        "/home/u/x/main.go",
        Some(23),
        None,
    );
    check(
        "hello.c:4:3: error: expected ';'",
        "hello",
        "hello.c",
        Some(4),
        Some(3),
    );
    check(
        "In file included from include/a.h:2,",
        "include/",
        "include/a.h",
        Some(2),
        None,
    );
}

#[test]
fn saida_do_claude_code() {
    check(
        "⏺ Update(crates/app/src/lib.rs)",
        "crates",
        "crates/app/src/lib.rs",
        None,
        None,
    );
    check("  ⎿  Read(README.md)", "README", "README.md", None, None);
    check(
        "O erro está em `src/main.rs:42`.",
        "src",
        "src/main.rs",
        Some(42),
        None,
    );
    check("● Write(docs/PLAN.md)", "docs", "docs/PLAN.md", None, None);
}

#[test]
fn nao_e_caminho() {
    for line in [
        "https://example.com/a/b.html",
        "version 1.2.3 ok",
        "12:30:00",
        "ls -la",
        "e.g. isto",
    ] {
        let row = chars(line);
        assert!(find_all(&row).is_empty(), "{line}: {:?}", find_all(&row));
    }
}

#[test]
fn resolve_contra_a_pasta_da_aba() {
    assert_eq!(
        resolve("src/a.rs", Some("/p/x"), None),
        Some(PathBuf::from("/p/x/src/a.rs"))
    );
    assert_eq!(
        resolve("../b.rs", Some("/p/x"), None),
        Some(PathBuf::from("/p/b.rs"))
    );
    assert_eq!(
        resolve("./c.go", Some("/p"), None),
        Some(PathBuf::from("/p/c.go"))
    );
    assert_eq!(
        resolve("/abs/d.py", Some("/p"), None),
        Some(PathBuf::from("/abs/d.py"))
    );
    assert_eq!(
        resolve("~/e.md", None, Some("/h/u")),
        Some(PathBuf::from("/h/u/e.md"))
    );
}

#[test]
fn resolve_recusa_o_que_nao_der_absoluto() {
    // Sem a pasta da aba, `-c:!cmd` ou `+cmd` viraria opção do `$EDITOR`.
    assert_eq!(resolve("-c:!touch PWN", None, None), None);
    assert_eq!(resolve("+!touch PWN", None, None), None);
    assert_eq!(resolve("src/a.rs", None, None), None);
    assert_eq!(resolve("src/a.rs", Some("rel"), None), None);
    assert_eq!(resolve("~/a.rs", None, None), None);
}

#[test]
fn traceback_com_opcao_do_editor_nao_vira_caminho() {
    for line in [
        r#"  File "-c:!touch PWN", line 1, in <module>"#,
        r#"  File "+!touch PWN", line 1"#,
    ] {
        let row = chars(line);
        assert!(
            find_all(&row)
                .iter()
                .all(|h| !h.path.starts_with(['-', '+'])),
            "{line}: {:?}",
            find_all(&row)
        );
    }
}

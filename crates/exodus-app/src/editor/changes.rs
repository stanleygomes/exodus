//! As mudanças do arquivo no git, sem GPUI: o diff (índice → arquivo,
//! HEAD → índice quando só há staged ou o usuário escolheu, ou o arquivo
//! inteiro se não rastreado) lido com o motor do `git_panel`,
//! as marcas da margem e o realce de cada lado do diff (o texto antigo vem
//! do índice, `git show :arq`; o novo, do disco), para a aba de diff ter
//! sintaxe como o editor.

use std::path::Path;
use std::sync::Arc;

use exodus_core::git::{FileDiff, LineKind, LocalRunner, Repo};

use super::lang::Lang;
use super::syntax::{SyntaxTheme, for_lang};
use crate::git_panel::diff_model::DiffSource;
use crate::text_edit::LineMark;
use crate::text_edit::buffer::Buffer;
use crate::text_edit::highlight::Span;

/// O diff de um arquivo e de onde ele veio.
pub struct Changes {
    /// O repositório.
    pub repo: Repo,
    /// Caminho relativo à raiz.
    pub rel: String,
    /// O diff (vazio = sem mudança).
    pub diff: Option<FileDiff>,
    /// Não staged, staged ou não rastreado.
    pub source: DiffSource,
    /// O texto do lado antigo (índice, ou HEAD no staged), se houver.
    pub old_text: Option<String>,
    /// O texto do lado novo quando não é o disco (o índice, no staged).
    pub new_text: Option<String>,
    /// Há mudança staged e não staged: dá para alternar entre as duas.
    pub both: bool,
}

/// Lê as mudanças de `path` (bloqueia: rode fora da thread da janela).
/// `want` escolhe entre não staged e staged; sem mudança desse lado, vale
/// o outro (arquivo só com mudança staged mostra o staged). `None` = fora
/// de um repositório git.
#[must_use]
pub fn load(path: &Path, want: DiffSource) -> Option<Changes> {
    let dir = path.parent()?;
    let repo = Repo::open(Arc::new(LocalRunner::new()), dir).ok()?;
    let root = std::fs::canonicalize(repo.root()).ok()?;
    let full = std::fs::canonicalize(path).ok()?;
    let rel = full
        .strip_prefix(&root)
        .ok()?
        .to_string_lossy()
        .into_owned();
    let tracked = repo
        .run(&["ls-files", "--error-unmatch", "--", &rel])
        .is_ok_and(|o| o.success());
    if !tracked {
        let diff = repo.diff_untracked(&rel).ok()?;
        return Some(Changes {
            repo,
            rel,
            diff,
            source: DiffSource::Untracked,
            old_text: None,
            new_text: None,
            both: false,
        });
    }
    let unstaged = repo.diff_unstaged(Some(&rel)).ok()?.into_iter().next();
    let staged = repo.diff_staged(Some(&rel)).ok()?.into_iter().next();
    let both = unstaged.is_some() && staged.is_some();
    let (diff, source) = match (unstaged, staged) {
        (u, Some(s)) if want == DiffSource::Staged || u.is_none() => (Some(s), DiffSource::Staged),
        (u, _) => (u, DiffSource::Unstaged),
    };
    let show = |rev: &str| {
        repo.run(&["show", &format!("{rev}:{rel}")])
            .ok()
            .filter(exodus_core::git::GitOutput::success)
            .and_then(|o| String::from_utf8(o.stdout).ok())
    };
    let (old_text, new_text) = if source == DiffSource::Staged {
        (show("HEAD"), show(""))
    } else {
        (show(""), None)
    };
    Some(Changes {
        repo,
        rel,
        diff,
        source,
        old_text,
        new_text,
        both,
    })
}

/// Marcas da margem (linha 0-based do arquivo novo → tipo): removidas
/// seguidas de adicionadas = alteradas; só adicionadas = novas; só
/// removidas = marca na linha de cima.
#[must_use]
pub fn marks(diff: &FileDiff) -> Vec<(usize, LineMark)> {
    let mut out = Vec::new();
    for hunk in &diff.hunks {
        let mut removed = 0usize;
        let mut next_new = hunk.new_start.max(1) as usize - 1;
        for l in &hunk.lines {
            match l.kind {
                LineKind::Removed => removed += 1,
                LineKind::Added => {
                    let kind = if removed > 0 {
                        removed -= 1;
                        LineMark::Modified
                    } else {
                        LineMark::Added
                    };
                    out.push((next_new, kind));
                    next_new += 1;
                }
                LineKind::Context => {
                    if removed > 0 {
                        out.push((next_new.saturating_sub(1), LineMark::Removed));
                        removed = 0;
                    }
                    next_new += 1;
                }
            }
        }
        if removed > 0 {
            out.push((next_new.saturating_sub(1), LineMark::Removed));
        }
    }
    out.sort_by_key(|(l, _)| *l);
    out.dedup_by_key(|(l, _)| *l);
    out
}

/// O realce de cada linha de `text` (para um lado do diff).
#[must_use]
pub fn side_spans(lang: Option<Lang>, theme: &SyntaxTheme, text: &str) -> Vec<Vec<Span>> {
    let Some(mut ts) = lang.and_then(|l| for_lang(l, theme.clone())) else {
        return Vec::new();
    };
    let buffer = Buffer::new(text);
    let lines = buffer.line_count();
    ts.tokens(&buffer, 0..lines)
        .into_iter()
        .map(|line| {
            line.into_iter()
                .map(|(range, kind)| Span {
                    range,
                    style: theme.style(kind),
                })
                .collect()
        })
        .collect()
}

/// O texto de um lado montado só com as linhas do diff (quando não há o
/// arquivo inteiro): linha `n` do arquivo fica na posição `n - 1`.
#[must_use]
pub fn side_from_hunks(diff: &FileDiff, new: bool) -> String {
    let mut lines: Vec<&str> = Vec::new();
    for hunk in &diff.hunks {
        for l in &hunk.lines {
            let no = if new { l.new_no } else { l.old_no };
            let Some(no) = no else { continue };
            let at = no.max(1) as usize - 1;
            if lines.len() <= at {
                lines.resize(at + 1, "");
            }
            lines[at] = &l.text;
        }
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use exodus_core::git::parse_diff;

    const DIFF: &str = "diff --git a/a.rs b/a.rs\n--- a/a.rs\n+++ b/a.rs\n@@ -1,4 +1,4 @@\n fn a() {}\n-fn b() {}\n+fn b2() {}\n fn c() {}\n-fn d() {}\n@@ -10,2 +10,3 @@\n x\n+y\n z\n";

    #[test]
    fn marcas_da_margem() {
        let d = &parse_diff(DIFF)[0];
        assert_eq!(
            marks(d),
            [
                (1, LineMark::Modified),
                (2, LineMark::Removed),
                (10, LineMark::Added),
            ]
        );
    }

    #[test]
    fn diff_com_realce_de_cada_lado() {
        let d = &parse_diff(DIFF)[0];
        let new = side_from_hunks(d, true);
        assert_eq!(new.lines().nth(1), Some("fn b2() {}"));
        let theme = SyntaxTheme::from_term(&crate::settings::themes::exodus_dark());
        let spans = side_spans(Some(Lang::Rust), &theme, &new);
        assert_eq!(spans[1][0].range, 0..2, "`fn` é palavra-chave");
        assert_eq!(
            spans[1][0].style,
            theme.style(super::super::syntax::TokenKind::Keyword)
        );
    }

    #[test]
    fn mudancas_num_repositorio_temporario() {
        let dir = tempfile::tempdir().unwrap();
        let git = |args: &[&str]| {
            std::process::Command::new("git")
                .args(args)
                .current_dir(dir.path())
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .output()
                .unwrap()
        };
        git(&["init", "-q"]);
        let p = dir.path().join("a.rs");
        std::fs::write(&p, "fn a() {}\nfn b() {}\n").unwrap();
        git(&["add", "a.rs"]);
        std::fs::write(&p, "fn a() {}\nfn b2() {}\nfn c() {}\n").unwrap();
        let ch = load(&p, DiffSource::Unstaged).unwrap();
        assert_eq!(ch.rel, "a.rs");
        assert_eq!(ch.source, DiffSource::Unstaged);
        assert_eq!(ch.old_text.as_deref(), Some("fn a() {}\nfn b() {}\n"));
        let m = marks(ch.diff.as_ref().unwrap());
        assert_eq!(m, [(1, LineMark::Modified), (2, LineMark::Added)]);
        let other = dir.path().join("novo.py");
        std::fs::write(&other, "print(1)\n").unwrap();
        let untracked = load(&other, DiffSource::Unstaged).unwrap();
        assert_eq!(untracked.source, DiffSource::Untracked);
    }

    #[test]
    fn so_staged_mostra_o_staged_contra_o_head() {
        let dir = tempfile::tempdir().unwrap();
        let git = |args: &[&str]| {
            std::process::Command::new("git")
                .args(args)
                .current_dir(dir.path())
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("GIT_AUTHOR_NAME", "t")
                .env("GIT_AUTHOR_EMAIL", "t@t")
                .env("GIT_COMMITTER_NAME", "t")
                .env("GIT_COMMITTER_EMAIL", "t@t")
                .output()
                .unwrap()
        };
        git(&["init", "-q"]);
        let p = dir.path().join("a.rs");
        std::fs::write(&p, "fn a() {}\n").unwrap();
        git(&["add", "a.rs"]);
        git(&["commit", "-qm", "c1"]);
        std::fs::write(&p, "fn a() {}\nfn b() {}\n").unwrap();
        git(&["add", "a.rs"]);
        let ch = load(&p, DiffSource::Unstaged).unwrap();
        assert_eq!(ch.source, DiffSource::Staged);
        assert!(ch.diff.is_some() && !ch.both);
        assert_eq!(ch.old_text.as_deref(), Some("fn a() {}\n"));
        assert_eq!(ch.new_text.as_deref(), Some("fn a() {}\nfn b() {}\n"));
        // Com os dois lados, escolhe e avisa que dá para alternar.
        std::fs::write(&p, "fn a() {}\nfn b() {}\nfn c() {}\n").unwrap();
        let un = load(&p, DiffSource::Unstaged).unwrap();
        assert!(un.both && un.source == DiffSource::Unstaged);
        let st = load(&p, DiffSource::Staged).unwrap();
        assert!(st.both && st.source == DiffSource::Staged);
    }
}

//! A camada do app contra repositórios temporários (`git init` com
//! usuário local, sem ler o config global): status → grupos, stage de
//! linha pela seleção do diff, commit/amend, branches, stash, conflito
//! resolvido por região, histórico paginado e push/pull com um remoto
//! local.

use std::path::Path;
use std::sync::Arc;

use exodus_core::git::{GitError, GitRunner, LocalRunner, PatchAction, PullMode, Repo, Resolution};
use tempfile::TempDir;

use super::diff_model::{DiffDoc, DiffSource, Layout, Row};
use super::groups::{GroupKind, groups};
use super::history::{History, PAGE};
use super::human::{Offer, explain};
use super::ops::{Op, run};
use super::snapshot::{Want, file_diff, load};

fn runner() -> Arc<dyn GitRunner> {
    Arc::new(
        LocalRunner::new()
            .with_env("GIT_CONFIG_GLOBAL", "/dev/null")
            .with_env("GIT_CONFIG_NOSYSTEM", "1")
            .with_config("user.name=Exodus Test")
            .with_config("user.email=test@example.com")
            .with_config("commit.gpgsign=false")
            .with_config("core.autocrlf=false")
            .with_config("protocol.file.allow=always"),
    )
}

struct Sandbox {
    dir: TempDir,
    repo: Repo,
}

fn init_at(path: &Path) -> Repo {
    let r = runner();
    let out = r.run(path, &["init", "-q", "-b", "main"], None).unwrap();
    assert!(out.success(), "{}", out.stderr);
    Repo::open(r, path).unwrap()
}

fn init() -> Sandbox {
    let dir = TempDir::new().unwrap();
    let repo = init_at(dir.path());
    Sandbox { dir, repo }
}

impl Sandbox {
    fn write(&self, rel: &str, text: &str) {
        std::fs::write(self.dir.path().join(rel), text).unwrap();
    }
    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.dir.path().join(rel)).unwrap()
    }
    fn git(&self, args: &[&str]) -> String {
        self.repo.run(args).unwrap().stdout_string()
    }
    fn commit(&self, rel: &str, text: &str, msg: &str) {
        self.write(rel, text);
        self.git(&["add", "--all"]);
        run(
            &self.repo,
            &Op::Commit {
                message: msg.into(),
                amend: false,
            },
        )
        .unwrap();
    }
}

fn lines(n: u32, edits: &[(u32, &str)]) -> String {
    (1..=n)
        .map(|i| {
            let t = edits
                .iter()
                .find(|(l, _)| *l == i)
                .map_or_else(|| format!("line {i}"), |(_, t)| (*t).to_owned());
            format!("{t}\n")
        })
        .collect()
}

/// A linha da tela de uma linha adicionada com `text`.
fn row_of(doc: &DiffDoc, text: &str) -> usize {
    doc.rows
        .iter()
        .position(|r| match r {
            Row::Line { hunk, line } => doc
                .line(*hunk, *line)
                .is_some_and(|l| l.text == text && l.kind != exodus_core::git::LineKind::Context),
            _ => false,
        })
        .unwrap()
}

#[test]
fn status_vira_grupos_com_contagem() {
    let sb = init();
    sb.commit("a.txt", "a\n", "base");
    sb.commit("b.txt", "b\n", "b");
    sb.write("a.txt", "a2\n");
    sb.write("b.txt", "b2\n");
    sb.git(&["add", "b.txt"]);
    sb.write("c.txt", "c\n");
    let snap = load(&sb.repo, &Want::default()).unwrap();
    let g = groups(&snap.status);
    let kinds: Vec<(GroupKind, usize)> = g.iter().map(|g| (g.kind, g.entries.len())).collect();
    assert_eq!(
        kinds,
        [
            (GroupKind::Staged, 1),
            (GroupKind::Changes, 1),
            (GroupKind::Untracked, 1)
        ]
    );
    assert_eq!(g[0].entries[0].path, "b.txt");
    assert_eq!(g[2].entries[0].letter, '?');
    assert_eq!(snap.status.branch.head.as_deref(), Some("main"));
}

#[test]
fn stage_de_uma_linha_pela_selecao_bate_com_diff_cached() {
    let sb = init();
    sb.commit("f.txt", &lines(8, &[]), "base");
    sb.write("f.txt", &lines(8, &[(3, "three"), (5, "five")]));
    let file = file_diff(&sb.repo, "f.txt", &DiffSource::Unstaged)
        .unwrap()
        .unwrap();
    let mut doc = DiffDoc::new(file, DiffSource::Unstaged, Layout::Unified);
    doc.click(row_of(&doc, "line 3"), None, false);
    doc.click(row_of(&doc, "three"), None, true);
    run(
        &sb.repo,
        &Op::Apply {
            file: doc.file.clone(),
            picks: doc.picks(),
            action: PatchAction::Stage,
        },
    )
    .unwrap();
    let cached = sb.git(&["diff", "--cached", "-U0"]);
    assert!(cached.contains("-line 3\n+three\n"), "{cached}");
    assert!(!cached.contains("five"), "{cached}");
    let left = sb.git(&["diff", "-U0"]);
    assert!(left.contains("+five") && !left.contains("three"), "{left}");
}

#[test]
fn arrasto_no_lado_a_lado_e_unstage_do_trecho() {
    let sb = init();
    sb.commit("f.txt", &lines(30, &[]), "base");
    sb.write("f.txt", &lines(30, &[(2, "two"), (25, "twenty five")]));
    sb.git(&["add", "f.txt"]);
    let file = file_diff(&sb.repo, "f.txt", &DiffSource::Staged)
        .unwrap()
        .unwrap();
    assert_eq!(file.hunks.len(), 2);
    let mut doc = DiffDoc::new(file, DiffSource::Staged, Layout::Split);
    let first = doc.header_row(0).unwrap();
    let second = doc.header_row(1).unwrap();
    doc.click(first + 1, Some(true), false);
    doc.drag_to(second - 1);
    let picks = doc.picks();
    assert_eq!(picks.len(), 1, "o arrasto ficou no primeiro trecho");
    let (hunk, picked) = (picks[0].0, picks[0].1.clone().unwrap());
    assert_eq!(hunk, 0);
    let mut texts: Vec<&str> = picked
        .iter()
        .filter_map(|&i| doc.line(0, i))
        .filter(|l| l.kind != exodus_core::git::LineKind::Context)
        .map(|l| l.text.as_str())
        .collect();
    texts.sort_unstable();
    assert_eq!(texts, ["line 2", "two"], "as linhas trocadas do trecho 1");
    run(
        &sb.repo,
        &Op::Apply {
            file: doc.file.clone(),
            picks,
            action: PatchAction::Unstage,
        },
    )
    .unwrap();
    let cached = sb.git(&["diff", "--cached"]);
    assert!(
        !cached.contains("+two") && cached.contains("+twenty five"),
        "{cached}"
    );
}

#[test]
fn descartar_linha_e_arquivo() {
    let sb = init();
    sb.commit("f.txt", &lines(6, &[]), "base");
    sb.write("f.txt", &lines(6, &[(1, "one"), (6, "six")]));
    let file = file_diff(&sb.repo, "f.txt", &DiffSource::Unstaged)
        .unwrap()
        .unwrap();
    let mut doc = DiffDoc::new(file, DiffSource::Unstaged, Layout::Unified);
    doc.click(row_of(&doc, "one"), None, false);
    doc.click(row_of(&doc, "line 1"), None, true);
    run(
        &sb.repo,
        &Op::Apply {
            file: doc.file.clone(),
            picks: doc.picks(),
            action: PatchAction::Discard,
        },
    )
    .unwrap();
    assert_eq!(sb.read("f.txt"), lines(6, &[(6, "six")]));
    sb.write("new.txt", "x\n");
    let status = sb.repo.status().unwrap();
    for change in status.changes.iter().chain(&status.untracked) {
        run(&sb.repo, &Op::Discard(change.clone())).unwrap();
    }
    assert!(groups(&sb.repo.status().unwrap()).is_empty());
}

#[test]
fn commit_e_amend() {
    let sb = init();
    sb.commit("a.txt", "a\n", "feat: primeiro");
    sb.write("a.txt", "b\n");
    run(&sb.repo, &Op::Stage(vec!["a.txt".into()])).unwrap();
    run(
        &sb.repo,
        &Op::Commit {
            message: "feat: segundo".into(),
            amend: true,
        },
    )
    .unwrap();
    assert_eq!(sb.git(&["rev-list", "--count", "HEAD"]).trim(), "1");
    assert_eq!(
        sb.repo.last_message().unwrap().unwrap().trim(),
        "feat: segundo"
    );
    let err = run(
        &sb.repo,
        &Op::Commit {
            message: "x".into(),
            amend: false,
        },
    )
    .unwrap_err();
    assert!(matches!(err, GitError::NothingToDo(_)), "{err:?}");
}

#[test]
fn branches_criar_renomear_trocar_e_apagar_protegido() {
    let sb = init();
    sb.commit("a.txt", "a\n", "base");
    run(&sb.repo, &Op::CreateBranch("feat/x".into())).unwrap();
    sb.commit("a.txt", "x\n", "x");
    run(
        &sb.repo,
        &Op::RenameBranch {
            old: "feat/x".into(),
            new: "feat/y".into(),
        },
    )
    .unwrap();
    run(
        &sb.repo,
        &Op::Switch {
            name: "main".into(),
            remote: false,
        },
    )
    .unwrap();
    let del = Op::DeleteBranch {
        name: "feat/y".into(),
        force: false,
    };
    let err = run(&sb.repo, &del).unwrap_err();
    assert_eq!(explain(&err).offer, Offer::ForceDelete);
    run(
        &sb.repo,
        &Op::DeleteBranch {
            name: "feat/y".into(),
            force: true,
        },
    )
    .unwrap();
    let names: Vec<String> = sb
        .repo
        .branches()
        .unwrap()
        .into_iter()
        .map(|b| b.name)
        .collect();
    assert_eq!(names, ["main"]);
}

#[test]
fn stash_com_mensagem_e_nao_rastreados() {
    let sb = init();
    sb.commit("a.txt", "a\n", "base");
    sb.write("a.txt", "changed\n");
    sb.write("new.txt", "n\n");
    run(
        &sb.repo,
        &Op::StashPush {
            message: "wip ui".into(),
            untracked: true,
        },
    )
    .unwrap();
    assert!(groups(&sb.repo.status().unwrap()).is_empty());
    let snap = load(
        &sb.repo,
        &Want {
            stashes: true,
            ..Want::default()
        },
    )
    .unwrap();
    let list = snap.stashes.unwrap();
    assert!(list[0].message.contains("wip ui"));
    let files = sb.repo.stash_diff(0).unwrap();
    assert!(files.iter().any(|f| f.path() == "a.txt"));
    let at = |s: &exodus_core::git::StashEntry| super::ops::StashRef {
        index: s.index,
        hash: s.hash.clone(),
    };
    run(&sb.repo, &Op::StashApply(at(&list[0]))).unwrap();
    assert_eq!(sb.read("a.txt"), "changed\n");
    sb.git(&["checkout", "--", "a.txt"]);
    sb.git(&["clean", "-fq"]);
    run(&sb.repo, &Op::StashPop(at(&list[0]))).unwrap();
    assert_eq!(sb.read("new.txt"), "n\n");
    run(
        &sb.repo,
        &Op::StashPush {
            message: String::new(),
            untracked: true,
        },
    )
    .unwrap();
    let list = sb.repo.stashes().unwrap();
    run(&sb.repo, &Op::StashDrop(at(&list[0]))).unwrap();
    assert!(sb.repo.stashes().unwrap().is_empty());
}

#[test]
fn conflito_resolvido_por_regiao() {
    let sb = init();
    sb.commit("a.txt", &lines(12, &[]), "base");
    sb.git(&["switch", "-q", "-c", "other"]);
    sb.commit(
        "a.txt",
        &lines(12, &[(2, "other 2"), (11, "other 11")]),
        "other",
    );
    sb.git(&["switch", "-q", "main"]);
    sb.commit(
        "a.txt",
        &lines(12, &[(2, "main 2"), (11, "main 11")]),
        "main",
    );
    assert_eq!(sb.repo.run_raw(&["merge", "other"], None).unwrap().code, 1);
    let g = groups(&sb.repo.status().unwrap());
    assert_eq!(g[0].kind, GroupKind::Conflicts);
    let path = "a.txt".to_owned();
    run(
        &sb.repo,
        &Op::ResolveRegion {
            path: path.clone(),
            index: 0,
            how: Resolution::Ours,
        },
    )
    .unwrap();
    let early = run(&sb.repo, &Op::MarkResolved(path.clone())).unwrap_err();
    assert!(matches!(early, GitError::Conflict(_)));
    run(
        &sb.repo,
        &Op::ResolveRegion {
            path: path.clone(),
            index: 0,
            how: Resolution::Both,
        },
    )
    .unwrap();
    run(&sb.repo, &Op::MarkResolved(path)).unwrap();
    assert_eq!(
        sb.read("a.txt"),
        lines(12, &[(2, "main 2"), (11, "main 11\nother 11")])
    );
    let status = sb.repo.status().unwrap();
    assert!(status.conflicts.is_empty() && status.has_staged());
}

mod selection;
mod sync;

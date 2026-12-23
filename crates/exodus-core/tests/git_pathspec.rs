//! Paths are literal: glob characters in a file name never match others.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use crate::common;

use exodus_core::git::{ChangeKind, FileChange};

fn change(path: &str, kind: ChangeKind) -> FileChange {
    FileChange {
        path: path.to_string(),
        orig_path: None,
        kind,
    }
}

#[test]
fn discarding_a_star_file_keeps_its_neighbours() {
    require_git!();
    let sb = common::init();
    for f in ["x*", "xa.txt", "xb.rs"] {
        sb.write(f, "old\n");
    }
    sb.commit_all("base");
    for f in ["x*", "xa.txt", "xb.rs"] {
        sb.write(f, "new\n");
    }
    sb.repo
        .discard_file(&change("x*", ChangeKind::Modified))
        .expect("discard");
    assert_eq!(sb.read("x*"), "old\n");
    assert_eq!(sb.read("xa.txt"), "new\n");
    assert_eq!(sb.read("xb.rs"), "new\n");
}

#[test]
fn cleaning_an_untracked_star_file_deletes_only_it() {
    require_git!();
    let sb = common::init();
    sb.commit_file("keep.txt", "k\n", "base");
    for f in ["n*", "na.txt", "nb.txt"] {
        sb.write(f, "u\n");
    }
    sb.repo
        .discard_file(&change("n*", ChangeKind::Untracked))
        .expect("clean");
    assert!(!sb.path().join("n*").exists());
    assert!(sb.path().join("na.txt").exists());
    assert!(sb.path().join("nb.txt").exists());
}

#[test]
fn bracket_names_stage_and_resolve_only_themselves() {
    require_git!();
    let sb = common::init();
    for f in ["a.txt", "b.txt", "[ab].txt"] {
        sb.write(f, "old\n");
    }
    sb.commit_all("base");
    for f in ["a.txt", "b.txt", "[ab].txt"] {
        sb.write(f, "new\n");
    }
    sb.repo.mark_resolved("[ab].txt").expect("mark resolved");
    let status = sb.repo.status().expect("status");
    let staged: Vec<&str> = status.staged.iter().map(|c| c.path.as_str()).collect();
    assert_eq!(staged, ["[ab].txt"]);
    sb.repo.unstage_paths(&["[ab].txt"]).expect("unstage");
    sb.repo.stage_paths(&["[ab].txt"]).expect("stage");
    let status = sb.repo.status().expect("status");
    assert_eq!(status.staged.len(), 1);
    assert_eq!(status.changes.len(), 2);
}

#[test]
fn twenty_thousand_paths_stage_and_unstage_in_one_go() {
    require_git!();
    let sb = common::init();
    sb.commit_file("keep.txt", "k\n", "base");
    let dir = sb.path().join("d");
    std::fs::create_dir(&dir).expect("mkdir");
    // ~2.8 MB of names: more than ARG_MAX (2 MB) would allow as arguments.
    let pad = "p".repeat(128);
    let paths: Vec<String> = (0..20_000).map(|i| format!("d/{pad}{i:05}")).collect();
    for p in &paths {
        std::fs::write(sb.path().join(p), "x").expect("write");
    }
    let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
    sb.repo.stage_paths(&refs).expect("stage all of them");
    let staged = sb.git(&["diff", "--cached", "--name-only", "-z"]);
    assert_eq!(staged.split('\0').filter(|p| !p.is_empty()).count(), 20_000);
    sb.repo.unstage_paths(&refs).expect("unstage all of them");
    assert!(sb.git(&["diff", "--cached", "--name-only"]).is_empty());
}

#[test]
fn status_respects_show_untracked_files() {
    require_git!();
    let sb = common::init();
    sb.commit_file("keep.txt", "k\n", "base");
    sb.write("out/a.txt", "a\n");
    sb.write("out/b.txt", "b\n");
    let all = sb.repo.status().expect("status");
    assert_eq!(all.untracked.len(), 2, "unset = one by one");
    assert!(!all.untracked_hidden);
    sb.git(&["config", "status.showUntrackedFiles", "normal"]);
    let normal = sb.repo.status().expect("status");
    let paths: Vec<&str> = normal.untracked.iter().map(|c| c.path.as_str()).collect();
    assert_eq!(paths, ["out/"]);
    // Discarding the folder entry removes the folder.
    sb.repo
        .discard_file(&normal.untracked[0])
        .expect("clean folder");
    assert!(!sb.path().join("out").exists());
    sb.write("n.txt", "n\n");
    sb.git(&["config", "status.showUntrackedFiles", "no"]);
    let hidden = sb.repo.status().expect("status");
    assert!(hidden.untracked.is_empty() && hidden.untracked_hidden);
}

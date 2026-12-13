//! Partial stage/unstage/discard, commit and amend.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

mod common;

use exodus_core::git::{
    ChangeKind, FileChange, GitError, LineKind, MESSAGE_LIMIT, PatchAction, check_message,
    line_fits, line_length,
};

/// 30 lines with edits at 3 (change), 5 (add after) and 28 (change).
fn edited() -> String {
    let mut s = String::new();
    for i in 1..=30 {
        match i {
            3 => s.push_str("three\n"),
            5 => s.push_str("line 5\nextra\n"),
            28 => s.push_str("twenty-eight\n"),
            _ => s.push_str(&format!("line {i}\n")),
        }
    }
    s
}

fn setup() -> common::Sandbox {
    let sb = common::init();
    sb.commit_file("f.txt", &common::numbered(30), "init");
    sb.write("f.txt", &edited());
    sb
}

fn index_of(lines: &[exodus_core::git::DiffLine], kind: LineKind, text: &str) -> usize {
    lines
        .iter()
        .position(|l| l.kind == kind && l.text == text)
        .expect("line")
}

#[test]
fn stage_one_hunk_leaves_the_other_unstaged() {
    require_git!();
    let sb = setup();
    let file = sb
        .repo
        .diff_unstaged(Some("f.txt"))
        .expect("diff")
        .remove(0);
    assert_eq!(file.hunks.len(), 2, "edits far apart make two hunks");
    sb.repo
        .apply_selection(&file, 1, None, PatchAction::Stage)
        .expect("stage");
    let cached = sb.git(&["diff", "--cached"]);
    assert!(cached.contains("+twenty-eight"));
    assert!(!cached.contains("+three") && !cached.contains("+extra"));
    let rest = sb.repo.diff_unstaged(None).expect("diff");
    assert_eq!(rest[0].hunks.len(), 1);
    assert!(sb.git(&["diff"]).contains("+extra"));
}

#[test]
fn stage_selected_lines_only() {
    require_git!();
    let sb = setup();
    let file = sb.repo.diff_unstaged(None).expect("diff").remove(0);
    let lines = &file.hunks[0].lines;
    // Stage only the added "extra" line; the "three" change stays out.
    let pick = [index_of(lines, LineKind::Added, "extra")];
    sb.repo
        .apply_selection(&file, 0, Some(&pick), PatchAction::Stage)
        .expect("stage");
    let cached = sb.git(&["diff", "--cached", "-U0"]);
    let changes: Vec<&str> = cached
        .lines()
        .filter(|l| l.starts_with(['+', '-']) && !l.starts_with("+++") && !l.starts_with("---"))
        .collect();
    assert_eq!(changes, vec!["+extra"]);
    // Now stage the removal of "line 3" but not its replacement.
    let file = sb.repo.diff_unstaged(None).expect("diff").remove(0);
    let pick = [index_of(&file.hunks[0].lines, LineKind::Removed, "line 3")];
    sb.repo
        .apply_selection(&file, 0, Some(&pick), PatchAction::Stage)
        .expect("stage");
    let cached = sb.git(&["diff", "--cached", "-U0"]);
    assert!(cached.contains("-line 3") && cached.contains("+extra") && !cached.contains("+three"));
    // The work tree is untouched.
    assert_eq!(sb.read("f.txt"), edited());
}

#[test]
fn unstage_selected_lines_and_hunk() {
    require_git!();
    let sb = setup();
    sb.git(&["add", "f.txt"]);
    let staged = sb.repo.diff_staged(None).expect("diff").remove(0);
    let pick = [index_of(&staged.hunks[0].lines, LineKind::Added, "extra")];
    sb.repo
        .apply_selection(&staged, 0, Some(&pick), PatchAction::Unstage)
        .expect("unstage");
    let cached = sb.git(&["diff", "--cached"]);
    assert!(
        !cached.contains("+extra") && cached.contains("+three") && cached.contains("+twenty-eight")
    );
    let staged = sb.repo.diff_staged(None).expect("diff").remove(0);
    sb.repo
        .apply_selection(&staged, 1, None, PatchAction::Unstage)
        .expect("unstage hunk");
    let cached = sb.git(&["diff", "--cached"]);
    assert!(!cached.contains("twenty-eight") && cached.contains("+three"));
    assert_eq!(sb.read("f.txt"), edited());
}

#[test]
fn discard_hunk_and_lines_in_work_tree() {
    require_git!();
    let sb = setup();
    let file = sb.repo.diff_unstaged(None).expect("diff").remove(0);
    sb.repo
        .apply_selection(&file, 1, None, PatchAction::Discard)
        .expect("discard hunk");
    assert!(sb.read("f.txt").contains("line 28") && sb.read("f.txt").contains("three"));
    let file = sb.repo.diff_unstaged(None).expect("diff").remove(0);
    let pick = [index_of(&file.hunks[0].lines, LineKind::Added, "extra")];
    sb.repo
        .apply_selection(&file, 0, Some(&pick), PatchAction::Discard)
        .expect("discard line");
    let text = sb.read("f.txt");
    assert!(!text.contains("extra") && text.contains("three"));
}

#[test]
fn selection_errors_are_typed() {
    require_git!();
    let sb = setup();
    let file = sb.repo.diff_unstaged(None).expect("diff").remove(0);
    let ctx = file.hunks[0]
        .lines
        .iter()
        .position(|l| l.kind == LineKind::Context)
        .expect("ctx");
    let r = sb
        .repo
        .apply_selection(&file, 0, Some(&[ctx]), PatchAction::Stage);
    assert!(matches!(r, Err(GitError::InvalidInput(_))));
    let r = sb.repo.apply_selection(&file, 9, None, PatchAction::Stage);
    assert!(matches!(r, Err(GitError::InvalidInput(_))));
}

#[test]
fn stale_patch_is_rejected_by_git() {
    require_git!();
    let sb = setup();
    let file = sb.repo.diff_unstaged(None).expect("diff").remove(0);
    // The index moves under the diff the UI is still showing.
    sb.write("f.txt", &common::numbered_with(30, &[(3, "zzz")]));
    sb.git(&["add", "f.txt"]);
    let r = sb.repo.apply_selection(&file, 0, None, PatchAction::Stage);
    assert!(r.is_err());
}

#[test]
fn whole_file_stage_unstage_discard() {
    require_git!();
    let sb = common::init();
    sb.write("a.txt", "a\n");
    sb.repo.stage_paths(&["a.txt"]).expect("stage");
    assert_eq!(sb.repo.status().expect("st").staged.len(), 1);
    // Unstage works before the first commit too.
    sb.repo.unstage_all().expect("unstage");
    assert_eq!(sb.repo.status().expect("st").untracked.len(), 1);
    sb.commit_all("init");
    sb.write("a.txt", "changed\n");
    sb.write("u.txt", "u\n");
    let change = |path: &str, kind| FileChange {
        path: path.into(),
        orig_path: None,
        kind,
    };
    sb.repo
        .discard_file(&change("a.txt", ChangeKind::Modified))
        .expect("discard");
    sb.repo
        .discard_file(&change("u.txt", ChangeKind::Untracked))
        .expect("clean");
    assert_eq!(sb.read("a.txt"), "a\n");
    assert!(!sb.path().join("u.txt").exists());
    sb.write("a.txt", "again\n");
    sb.repo.stage_all().expect("all");
    sb.repo.unstage_all().expect("unstage all");
    let st = sb.repo.status().expect("st");
    assert!(st.staged.is_empty() && st.changes.len() == 1);
}

#[test]
fn commit_amend_and_last_message() {
    require_git!();
    let sb = common::init();
    assert_eq!(sb.repo.last_message().expect("msg"), None);
    sb.write("a.txt", "a\n");
    sb.git(&["add", "a.txt"]);
    sb.repo
        .commit("feat: first\n\n# not a comment\ncorpo", false)
        .expect("commit");
    let msg = sb.repo.last_message().expect("msg").expect("some");
    assert_eq!(msg, "feat: first\n\n# not a comment\ncorpo");
    sb.write("b.txt", "b\n");
    sb.git(&["add", "b.txt"]);
    sb.repo.commit("feat: first, amended", true).expect("amend");
    assert_eq!(sb.git(&["rev-list", "--count", "HEAD"]).trim(), "1");
    assert_eq!(
        sb.git(&["show", "--stat", "--format=%s"]).lines().next(),
        Some("feat: first, amended")
    );
    sb.write("c.txt", "c\n");
    sb.git(&["add", "c.txt"]);
    sb.repo.amend_no_edit().expect("amend no edit");
    assert_eq!(
        sb.repo.last_message().expect("msg").as_deref(),
        Some("feat: first, amended")
    );
    assert_eq!(sb.git(&["rev-list", "--count", "HEAD"]).trim(), "1");
}

#[test]
fn commit_without_staged_changes_is_nothing_to_do() {
    require_git!();
    let sb = common::init();
    sb.commit_file("a.txt", "a\n", "init");
    let r = sb.repo.commit("empty", false);
    assert!(matches!(r, Err(GitError::NothingToDo(_))), "{r:?}");
    assert!(matches!(
        sb.repo.commit("  \n", false),
        Err(GitError::InvalidInput(_))
    ));
}

#[test]
fn message_check_counts_characters_per_line() {
    assert_eq!(line_length("áéí"), 3);
    assert!(line_fits(&"x".repeat(72), MESSAGE_LIMIT));
    assert!(!line_fits(&"x".repeat(73), MESSAGE_LIMIT));
    let msg = format!("{}\n\nshort\n{}", "a".repeat(80), "b".repeat(72));
    let report = check_message(&msg, MESSAGE_LIMIT);
    assert_eq!(report.subject_len, 80);
    assert_eq!(report.too_long, vec![0]);
    assert!(!report.is_ok());
    assert!(check_message("ok", MESSAGE_LIMIT).is_ok());
    assert!(check_message("  ", MESSAGE_LIMIT).empty);
}

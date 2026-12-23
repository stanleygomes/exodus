//! A user's exotic `~/.gitconfig` must not change what the engine parses
//! or which file a partial patch lands on.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use crate::common;

use common::Config;
use exodus_core::git::{LineKind, PatchAction};

#[test]
fn partial_stage_of_a_nested_file_hits_that_file() {
    require_git!();
    let sb = common::init_with(Config::Hostile);
    sb.commit_file("src/a.rs", &common::numbered(20), "init");
    sb.commit_file("a.rs", "root\n", "decoy");
    sb.write(
        "src/a.rs",
        &common::numbered_with(20, &[(3, "three"), (18, "x")]),
    );
    let file = sb.repo.diff_unstaged(None).expect("diff").remove(0);
    assert_eq!(file.path(), "src/a.rs");
    assert_eq!(file.old_path.as_deref(), Some("src/a.rs"));
    // No textconv: the lines are the real ones, not upper-cased.
    let pick = file.hunks[0]
        .lines
        .iter()
        .position(|l| l.kind == LineKind::Added && l.text == "three")
        .expect("raw line, no textconv");
    sb.repo
        .apply_selection(&file, 0, Some(&[pick]), PatchAction::Stage)
        .expect("stage line");
    assert_eq!(sb.index_blob("a.rs"), "root\n");
    let index = sb.index_blob("src/a.rs");
    assert!(index.contains("three\n") && index.contains("line 3\n"));
    assert!(!index.contains("\nx\n"));
}

#[test]
fn untracked_and_stash_diffs_keep_real_paths() {
    require_git!();
    let sb = common::init_with(Config::Hostile);
    sb.commit_file("keep.txt", "k\n", "init");
    sb.write("src/new.rs", "fn main() {}\n");
    let diff = sb
        .repo
        .diff_untracked("src/new.rs")
        .expect("diff")
        .expect("some");
    assert_eq!(diff.path(), "src/new.rs");
    assert_eq!(diff.hunks[0].lines[0].text, "fn main() {}");
    sb.write("keep.txt", "changed\n");
    sb.repo.stash_push(None, true).expect("stash");
    let paths: Vec<String> = sb
        .repo
        .stash_diff(0)
        .expect("stash diff")
        .iter()
        .map(|f| f.path().to_string())
        .collect();
    assert!(paths.contains(&"keep.txt".to_string()), "{paths:?}");
    assert!(paths.contains(&"src/new.rs".to_string()), "{paths:?}");
}

//! Partial stage edge cases: bytes that are not UTF-8, and files that only
//! go whole (new, deleted).

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use crate::common;

use exodus_core::git::{GitError, LineKind, PatchAction};

/// Latin-1 lines (`é` is the single byte 0xE9).
fn latin1(lines: &[&[u8]]) -> Vec<u8> {
    lines.iter().flat_map(|l| [*l, b"\n"].concat()).collect()
}

fn blob(sb: &common::Sandbox, rel: &str) -> Vec<u8> {
    sb.repo
        .run(&["cat-file", "blob", &format!(":{rel}")])
        .expect("blob")
        .stdout
}

#[test]
fn latin1_lines_are_staged_byte_for_byte() {
    require_git!();
    let sb = common::init();
    let path = sb.path().join("l.txt");
    std::fs::write(&path, latin1(&[b"caf\xe9", b"one", b"two", b"na\xefve"])).expect("write");
    sb.commit_all("base");
    std::fs::write(&path, latin1(&[b"CAF\xc9", b"one", b"two", b"na\xefve!"])).expect("write");
    let file = sb.repo.diff_unstaged(None).expect("diff").remove(0);
    let lines = &file.hunks[0].lines;
    let first = lines
        .iter()
        .position(|l| l.kind == LineKind::Added && l.bytes() == b"CAF\xc9")
        .expect("raw bytes kept");
    assert_eq!(lines[first].text, "CAF\u{fffd}", "shown lossily");
    let removed = lines
        .iter()
        .position(|l| l.kind == LineKind::Removed && l.bytes() == b"caf\xe9")
        .expect("removed line");
    sb.repo
        .apply_selection(&file, 0, Some(&[removed, first]), PatchAction::Stage)
        .expect("stage the Latin-1 line");
    assert_eq!(
        blob(&sb, "l.txt"),
        latin1(&[b"CAF\xc9", b"one", b"two", b"na\xefve"])
    );
    // And back out of the index, still exact.
    let staged = sb.repo.diff_staged(None).expect("diff").remove(0);
    sb.repo
        .apply_selection(&staged, 0, None, PatchAction::Unstage)
        .expect("unstage");
    assert_eq!(
        blob(&sb, "l.txt"),
        latin1(&[b"caf\xe9", b"one", b"two", b"na\xefve"])
    );
}

#[test]
fn new_and_deleted_files_refuse_a_partial_selection() {
    require_git!();
    let sb = common::init();
    sb.commit_file("gone.txt", "a\nb\n", "base");
    sb.write("new.txt", "x\ny\n");
    let untracked = sb
        .repo
        .diff_untracked("new.txt")
        .expect("diff")
        .expect("some");
    let r = sb
        .repo
        .apply_selection(&untracked, 0, Some(&[0]), PatchAction::Stage);
    assert!(matches!(r, Err(GitError::WholeFileOnly(_))), "{r:?}");
    // The whole hunk is the whole file: that one works.
    sb.repo
        .apply_selection(&untracked, 0, Some(&[0, 1]), PatchAction::Stage)
        .expect("whole new file");
    assert_eq!(sb.index_blob("new.txt"), "x\ny\n");
    std::fs::remove_file(sb.path().join("gone.txt")).expect("rm");
    sb.git(&["add", "gone.txt"]);
    let staged = sb
        .repo
        .diff_staged(Some("gone.txt"))
        .expect("diff")
        .remove(0);
    let r = sb
        .repo
        .apply_selection(&staged, 0, Some(&[1]), PatchAction::Unstage);
    assert!(matches!(r, Err(GitError::WholeFileOnly(_))), "{r:?}");
    let added = sb
        .repo
        .diff_staged(Some("new.txt"))
        .expect("diff")
        .remove(0);
    let r = sb
        .repo
        .apply_selection(&added, 0, Some(&[0]), PatchAction::Unstage);
    assert!(matches!(r, Err(GitError::WholeFileOnly(_))), "{r:?}");
    assert!(r.unwrap_err().to_string().contains("new.txt"));
}

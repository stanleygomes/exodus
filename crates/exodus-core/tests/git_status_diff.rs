//! Status groups, diff parsing and the side by side model.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use crate::common;

use exodus_core::git::{
    ChangeKind, ConflictKind, FileState, LineKind, SideBySide, SideRow, parse_diff,
};

#[test]
fn status_on_empty_repo_has_branch_without_commit() {
    require_git!();
    let sb = common::init();
    sb.write("new.txt", "hi\n");
    let st = sb.repo.status().expect("status");
    assert_eq!(st.branch.head.as_deref(), Some("main"));
    assert!(st.branch.oid.is_none());
    assert_eq!(st.untracked.len(), 1);
    assert_eq!(st.untracked[0].path, "new.txt");
}

#[test]
fn ignored_lists_folders_once() {
    require_git!();
    let sb = common::init();
    sb.write(".gitignore", "target/\n*.log\n");
    sb.write("target/debug/a.o", "x");
    sb.write("run.log", "x");
    sb.write("src/main.rs", "fn main() {}\n");
    let mut ignored = sb.repo.ignored().expect("ignored");
    ignored.sort();
    assert_eq!(ignored, ["run.log", "target/"]);
}

#[test]
fn folders_skip_ignored() {
    require_git!();
    let sb = common::init();
    sb.write(".gitignore", "target/\n");
    sb.write("target/debug/a.o", "x");
    sb.write("src/deep/lib.rs", "x");
    sb.git(&["add", "src"]);
    sb.write("loose/new.txt", "u\n");
    let folders = sb.repo.folders().expect("folders");
    assert_eq!(folders, ["", "loose", "src", "src/deep"]);
}

#[test]
fn status_has_all_groups() {
    require_git!();
    let sb = common::init();
    common::make_conflict(&sb);
    sb.write("staged.txt", "new\n");
    sb.git(&["add", "staged.txt"]);
    sb.write("y.txt", "y changed\n");
    sb.write("loose/untracked.txt", "u\n");
    let st = sb.repo.status().expect("status");
    assert_eq!(st.conflicts.len(), 1);
    assert_eq!(st.conflicts[0].path, "a.txt");
    assert_eq!(st.conflicts[0].kind, ConflictKind::BothModified);
    assert!(
        st.staged
            .iter()
            .any(|c| c.path == "staged.txt" && c.kind == ChangeKind::Added)
    );
    assert!(
        st.changes
            .iter()
            .any(|c| c.path == "y.txt" && c.kind == ChangeKind::Modified)
    );
    assert_eq!(st.untracked.len(), 1);
    assert_eq!(st.untracked[0].path, "loose/untracked.txt");
    assert!(st.has_staged());
}

#[test]
fn file_both_staged_and_modified_appears_in_two_groups() {
    require_git!();
    let sb = common::init();
    sb.commit_file("f.txt", "1\n", "init");
    sb.write("f.txt", "2\n");
    sb.git(&["add", "f.txt"]);
    sb.write("f.txt", "3\n");
    let st = sb.repo.status().expect("status");
    assert_eq!(st.staged.len(), 1);
    assert_eq!(st.changes.len(), 1);
}

#[test]
fn status_reports_rename_and_delete() {
    require_git!();
    let sb = common::init();
    sb.commit_file("old name.txt", &common::numbered(10), "init");
    sb.commit_file("gone.txt", "bye\n", "second");
    sb.git(&["mv", "old name.txt", "new name.txt"]);
    std::fs::remove_file(sb.path().join("gone.txt")).expect("rm");
    let st = sb.repo.status().expect("status");
    let renamed = st
        .staged
        .iter()
        .find(|c| c.kind == ChangeKind::Renamed)
        .expect("renamed");
    assert_eq!(renamed.path, "new name.txt");
    assert_eq!(renamed.orig_path.as_deref(), Some("old name.txt"));
    assert!(
        st.changes
            .iter()
            .any(|c| c.path == "gone.txt" && c.kind == ChangeKind::Deleted)
    );
}

#[test]
fn diff_has_hunks_and_line_numbers() {
    require_git!();
    let sb = common::init();
    sb.commit_file("f.txt", &common::numbered(10), "init");
    sb.write("f.txt", &common::numbered_with(10, &[(5, "five")]));
    let files = sb.repo.diff_unstaged(None).expect("diff");
    assert_eq!(files.len(), 1);
    let hunk = &files[0].hunks[0];
    assert_eq!(
        (hunk.old_start, hunk.old_len, hunk.new_start, hunk.new_len),
        (2, 7, 2, 7)
    );
    let removed = hunk
        .lines
        .iter()
        .find(|l| l.kind == LineKind::Removed)
        .expect("removed");
    assert_eq!((removed.old_no, removed.new_no), (Some(5), None));
    let added = hunk
        .lines
        .iter()
        .find(|l| l.kind == LineKind::Added)
        .expect("added");
    assert_eq!(
        (added.old_no, added.new_no, added.text.as_str()),
        (None, Some(5), "five")
    );
}

#[test]
fn diff_new_deleted_rename_mode_and_binary() {
    require_git!();
    let sb = common::init();
    sb.commit_file("ren.txt", &common::numbered(20), "a");
    sb.commit_file("del.txt", "bye\n", "b");
    sb.commit_file("mode.sh", "echo\n", "c");
    sb.git(&["mv", "ren.txt", "renamed.txt"]);
    sb.write("renamed.txt", &common::numbered_with(20, &[(3, "changed")]));
    sb.git(&["rm", "-q", "del.txt"]);
    sb.write("bin.dat", "a\0b\0c");
    sb.git(&["add", "renamed.txt", "bin.dat"]);
    sb.git(&["update-index", "--chmod=+x", "mode.sh"]);
    let files = sb.repo.diff_staged(None).expect("diff");
    let by = |p: &str| {
        files
            .iter()
            .find(|f| f.path() == p)
            .unwrap_or_else(|| panic!("{p}"))
    };
    let ren = by("renamed.txt");
    assert_eq!(ren.state, FileState::Renamed);
    assert_eq!(ren.old_path.as_deref(), Some("ren.txt"));
    assert!(ren.similarity.is_some_and(|s| s > 50));
    assert_eq!(by("del.txt").state, FileState::Deleted);
    assert_eq!(by("del.txt").new_path, None);
    let bin = by("bin.dat");
    assert!(bin.binary && bin.hunks.is_empty());
    assert_eq!(bin.state, FileState::Added);
    let mode = by("mode.sh");
    assert_eq!(mode.old_mode.as_deref(), Some("100644"));
    assert_eq!(mode.new_mode.as_deref(), Some("100755"));
    assert!(mode.hunks.is_empty());
}

#[test]
fn diff_marks_missing_newline_and_untracked_files() {
    require_git!();
    let sb = common::init();
    sb.commit_file("n.txt", "a\nb", "init");
    sb.write("n.txt", "a\nc");
    let files = sb.repo.diff_unstaged(None).expect("diff");
    let lines = &files[0].hunks[0].lines;
    assert!(
        lines
            .iter()
            .filter(|l| l.kind != LineKind::Context)
            .all(|l| l.no_newline)
    );
    sb.write("u.txt", "one\ntwo\n");
    let diff = sb
        .repo
        .diff_untracked("u.txt")
        .expect("diff")
        .expect("some");
    assert_eq!(diff.state, FileState::Added);
    assert_eq!(diff.path(), "u.txt");
    assert_eq!(diff.hunks[0].lines.len(), 2);
}

#[test]
fn parser_handles_quoted_paths_and_multiple_files() {
    let text = "diff --git \"a/t\\303\\251 x.txt\" \"b/t\\303\\251 x.txt\"\n\
                index 1..2 100644\n--- \"a/t\\303\\251 x.txt\"\n+++ \"b/t\\303\\251 x.txt\"\n\
                @@ -1 +1 @@\n-a\n+b\n\
                diff --git a/s p.txt b/s p.txt\nold mode 100644\nnew mode 100755\n";
    let files = parse_diff(text);
    assert_eq!(files.len(), 2);
    assert_eq!(files[0].path(), "té x.txt");
    assert_eq!(files[0].hunks[0].old_len, 1);
    assert_eq!(files[1].path(), "s p.txt");
    assert_eq!(files[1].new_mode.as_deref(), Some("100755"));
}

#[test]
fn side_by_side_pairs_removed_and_added() {
    let text = "diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1,4 +1,5 @@ fn x\n \
                keep\n-old1\n-old2\n+new1\n+new2\n+new3\n tail\n";
    let diff = &parse_diff(text)[0];
    let sbs = SideBySide::from_diff(diff);
    assert!(matches!(&sbs.rows[0], SideRow::Hunk { header, .. } if header.ends_with("fn x")));
    let pairs: Vec<(Option<&str>, Option<&str>)> = sbs.rows[1..]
        .iter()
        .map(|r| match r {
            SideRow::Line { left, right, .. } => (
                left.as_ref().map(|c| c.text.as_str()),
                right.as_ref().map(|c| c.text.as_str()),
            ),
            SideRow::Hunk { .. } => (None, None),
        })
        .collect();
    assert_eq!(
        pairs,
        vec![
            (Some("keep"), Some("keep")),
            (Some("old1"), Some("new1")),
            (Some("old2"), Some("new2")),
            (None, Some("new3")),
            (Some("tail"), Some("tail")),
        ]
    );
}

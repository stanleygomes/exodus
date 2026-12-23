//! History graph, merge conflicts resolved by region, blame.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use crate::common;

use std::collections::BTreeSet;

use exodus_core::git::{ConflictFile, EdgeKind, GitError, GraphCommit, LogCursor, Resolution};

/// main: c1 - c2 - merge; feat: c1 - f1 - f2 (merged into main).
fn merged_history() -> common::Sandbox {
    let sb = common::init();
    sb.commit_file("a.txt", "1\n", "c1");
    sb.git(&["switch", "-q", "-c", "feat"]);
    sb.commit_file("f.txt", "f1\n", "f1");
    sb.commit_file("f.txt", "f2\n", "f2");
    sb.git(&["switch", "-q", "main"]);
    sb.commit_file("b.txt", "2\n", "c2");
    sb.git(&["merge", "-q", "--no-ff", "-m", "merge feat", "feat"]);
    sb
}

fn all_pages(sb: &common::Sandbox, size: usize) -> Vec<GraphCommit> {
    let mut cursor = LogCursor::new();
    let mut all = Vec::new();
    while !cursor.is_finished() {
        all.extend(sb.repo.log_page(&mut cursor, size, true).expect("page"));
    }
    all
}

#[test]
fn log_is_paginated_and_pages_agree_with_one_big_page() {
    require_git!();
    let sb = merged_history();
    let one = all_pages(&sb, 100);
    let paged = all_pages(&sb, 2);
    assert_eq!(one.len(), 5);
    assert_eq!(one, paged, "paging must not change commits or graph rows");
    let merge = &one[0].commit;
    assert_eq!(merge.subject, "merge feat");
    assert_eq!(merge.parents.len(), 2);
    assert_eq!(merge.author_name, "Exodus Test");
    assert!(
        merge.refs.iter().any(|r| r.contains("main")),
        "{:?}",
        merge.refs
    );
    let root = one.last().expect("root");
    assert!(root.commit.parents.is_empty());
    assert_eq!(root.commit.subject, "c1");
}

#[test]
fn graph_rows_connect_and_merge_opens_a_second_lane() {
    require_git!();
    let sb = merged_history();
    let rows = all_pages(&sb, 100);
    let first = &rows[0].graph;
    assert_eq!(first.column, 0);
    let outs: Vec<usize> = first
        .edges
        .iter()
        .filter(|e| e.kind == EdgeKind::Out)
        .map(|e| e.to)
        .collect();
    assert_eq!(outs.len(), 2, "merge commit has two parents");
    assert_ne!(outs[0], outs[1]);
    assert!(rows.iter().any(|r| r.graph.columns >= 2));
    // What leaves a row at the bottom enters the next row at the top.
    for pair in rows.windows(2) {
        let bottom: BTreeSet<usize> = pair[0]
            .graph
            .edges
            .iter()
            .filter(|e| e.kind != EdgeKind::In)
            .map(|e| e.to)
            .collect();
        let top: BTreeSet<usize> = pair[1]
            .graph
            .edges
            .iter()
            .filter(|e| e.kind != EdgeKind::Out)
            .map(|e| e.from)
            .collect();
        assert_eq!(
            bottom, top,
            "{} -> {}",
            pair[0].commit.subject, pair[1].commit.subject
        );
    }
    // The last row closes every lane.
    let last = &rows[rows.len() - 1].graph;
    assert!(
        last.edges
            .iter()
            .all(|e| e.kind == EdgeKind::In || e.kind == EdgeKind::Through)
    );
}

#[test]
fn log_of_all_branches_leaves_the_stash_out() {
    require_git!();
    let sb = merged_history();
    std::fs::write(sb.dir.path().join("a.txt"), "draft\n").expect("write");
    sb.git(&["stash", "push", "-q", "-m", "draft"]);
    let rows = all_pages(&sb, 100);
    assert_eq!(rows.len(), 5, "only the real commits");
    assert!(
        rows.iter()
            .all(|r| !r.commit.subject.starts_with("index on")
                && !r.commit.subject.contains("draft")),
        "{:?}",
        rows.iter().map(|r| &r.commit.subject).collect::<Vec<_>>()
    );
}

#[test]
fn log_of_empty_repo_is_empty() {
    require_git!();
    let sb = common::init();
    let mut cursor = LogCursor::new();
    assert!(
        sb.repo
            .log_page(&mut cursor, 10, false)
            .expect("page")
            .is_empty()
    );
    assert!(cursor.is_finished());
}

#[test]
fn show_commit_lists_files_of_the_commit() {
    require_git!();
    let sb = merged_history();
    let rows = all_pages(&sb, 100);
    let f2 = rows.iter().find(|r| r.commit.subject == "f2").expect("f2");
    let files = sb.repo.show_commit(&f2.commit.hash).expect("show");
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].path(), "f.txt");
}

fn assert_region_result(text: &str) {
    assert!(text.contains("other 2\n") && !text.contains("main 2"));
    assert!(text.contains("main 11\nother 11\n"));
    assert!(!text.contains("<<<<<<<") && !text.contains(">>>>>>>"));
}

#[test]
fn conflict_is_resolved_region_by_region() {
    require_git!();
    let sb = common::init();
    common::make_conflict(&sb);
    let entries = sb.repo.conflicted_files().expect("conflicts");
    assert_eq!(entries.len(), 1);
    let file = sb.repo.read_conflicts("a.txt").expect("read");
    let regions = file.regions();
    assert_eq!(regions.len(), 2);
    assert_eq!(regions[0].ours, "main 2\n");
    assert_eq!(regions[0].theirs, "other 2\n");
    assert_eq!(regions[0].ours_label(), "HEAD");
    assert_eq!(regions[0].theirs_label(), "other");
    // Still open: cannot be marked as resolved yet.
    assert!(matches!(
        sb.repo.mark_resolved("a.txt"),
        Err(GitError::Conflict(_))
    ));
    sb.repo
        .resolve_region("a.txt", 0, Resolution::Theirs)
        .expect("region 0");
    assert_eq!(
        sb.repo
            .read_conflicts("a.txt")
            .expect("read")
            .regions()
            .len(),
        1
    );
    sb.repo
        .resolve_region("a.txt", 0, Resolution::Both)
        .expect("region 1");
    assert_region_result(&sb.read("a.txt"));
    sb.repo.mark_resolved("a.txt").expect("mark");
    assert!(sb.repo.status().expect("status").conflicts.is_empty());
    sb.repo
        .commit("merge other", false)
        .expect("conclude merge");
    assert_eq!(
        sb.git(&["rev-list", "--parents", "-n1", "HEAD"])
            .split_whitespace()
            .count(),
        3
    );
}

#[test]
fn resolving_with_ours_keeps_our_lines_and_whole_file_side_works() {
    require_git!();
    let sb = common::init();
    common::make_conflict(&sb);
    let mut file = sb.repo.read_conflicts("a.txt").expect("read");
    file.resolve_all(Resolution::Ours);
    assert!(file.regions().is_empty());
    assert!(file.render().contains("main 2") && !file.render().contains("other 2"));
    sb.repo.resolve_whole_file("a.txt", false).expect("theirs");
    assert!(sb.read("a.txt").contains("other 11"));
    assert!(sb.repo.status().expect("status").conflicts.is_empty());
}

#[test]
fn conflict_paths_cannot_escape_the_repo() {
    require_git!();
    let sb = common::init();
    assert!(matches!(
        sb.repo.read_conflicts("../x"),
        Err(GitError::InvalidInput(_))
    ));
    assert!(matches!(
        sb.repo.read_conflicts("/etc/passwd"),
        Err(GitError::InvalidInput(_))
    ));
}

#[test]
fn parser_reads_diff3_and_ignores_unterminated_markers() {
    let text =
        "top\n<<<<<<< HEAD\nours\n||||||| base\norig\n=======\ntheirs\n>>>>>>> topic\nbottom\n";
    let file = ConflictFile::parse(text);
    let region = file.regions()[0].clone();
    assert_eq!(
        (region.ours.as_str(), region.theirs.as_str()),
        ("ours\n", "theirs\n")
    );
    assert_eq!(region.base.as_deref(), Some("orig\n"));
    assert_eq!(file.render(), text, "untouched file renders identically");
    let broken = "a\n<<<<<<< HEAD\nb\n";
    let file = ConflictFile::parse(broken);
    assert!(file.regions().is_empty());
    assert_eq!(file.render(), broken);
    let mut crlf = ConflictFile::parse("<<<<<<< a\r\nx\r\n=======\r\ny\r\n>>>>>>> b\r\n");
    crlf.resolve(0, Resolution::Both).expect("resolve");
    assert_eq!(crlf.render(), "x\r\ny\r\n");
    assert!(matches!(
        crlf.resolve(0, Resolution::Ours),
        Err(GitError::InvalidInput(_))
    ));
}

#[test]
fn blame_attributes_lines_to_commits() {
    require_git!();
    let sb = common::init();
    sb.commit_file("a.txt", "one\ntwo\n", "first");
    sb.commit_file("a.txt", "one\nTWO\nthree\n", "second");
    let lines = sb.repo.blame("a.txt").expect("blame");
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0].summary, "first");
    assert_eq!(lines[1].summary, "second");
    assert_eq!((lines[1].line, lines[1].text.as_str()), (2, "TWO"));
    assert_eq!(lines[2].author, "Exodus Test");
    assert!(lines[0].timestamp > 0);
}

/// Asserts the lane invariants for every pair of adjacent rows.
fn assert_connected(rows: &[GraphCommit]) {
    for pair in rows.windows(2) {
        let bottom: BTreeSet<usize> = pair[0]
            .graph
            .edges
            .iter()
            .filter(|e| e.kind != EdgeKind::In)
            .map(|e| e.to)
            .collect();
        let top: BTreeSet<usize> = pair[1]
            .graph
            .edges
            .iter()
            .filter(|e| e.kind != EdgeKind::Out)
            .map(|e| e.from)
            .collect();
        assert_eq!(
            bottom, top,
            "{} -> {}",
            pair[0].commit.subject, pair[1].commit.subject
        );
    }
    for row in rows {
        let outs = row
            .graph
            .edges
            .iter()
            .filter(|e| e.kind == EdgeKind::Out)
            .count();
        assert_eq!(outs, row.commit.parents.len(), "{}", row.commit.subject);
        let max = row
            .graph
            .edges
            .iter()
            .flat_map(|e| [e.from, e.to])
            .max()
            .unwrap_or(0);
        assert!(row.graph.columns > max.max(row.graph.column));
    }
}

#[test]
fn graph_with_many_branches_and_an_octopus_merge_stays_consistent() {
    require_git!();
    let sb = common::init();
    sb.commit_file("a.txt", "1\n", "base");
    for name in ["b1", "b2", "b3"] {
        sb.git(&["switch", "-q", "-c", name, "main"]);
        sb.commit_file(&format!("{name}.txt"), "x\n", &format!("{name} one"));
        sb.commit_file(&format!("{name}.txt"), "y\n", &format!("{name} two"));
    }
    sb.git(&["switch", "-q", "main"]);
    sb.commit_file("m.txt", "m\n", "main work");
    sb.git(&["merge", "-q", "--no-ff", "-m", "merge b1", "b1"]);
    sb.git(&["merge", "-q", "--no-ff", "-m", "octopus", "b2", "b3"]);
    sb.commit_file("m2.txt", "m\n", "after octopus");
    let big = all_pages(&sb, 100);
    assert_eq!(big.len(), 11);
    assert_connected(&big);
    let octo = big
        .iter()
        .find(|r| r.commit.subject == "octopus")
        .expect("octopus");
    assert_eq!(octo.commit.parents.len(), 3);
    assert!(octo.graph.columns >= 3);
    for size in [1, 2, 3, 7] {
        assert_eq!(big, all_pages(&sb, size), "page size {size}");
    }
}

#[test]
fn graph_follows_only_head_when_all_is_off() {
    require_git!();
    let sb = merged_history();
    sb.git(&["switch", "-q", "-c", "side", "HEAD~1"]);
    sb.commit_file("s.txt", "s\n", "side only");
    sb.git(&["switch", "-q", "main"]);
    let mut cursor = LogCursor::new();
    let head_only = sb.repo.log_page(&mut cursor, 100, false).expect("page");
    assert!(head_only.iter().all(|r| r.commit.subject != "side only"));
    assert_connected(&head_only);
    let with_all = all_pages(&sb, 100);
    assert!(with_all.iter().any(|r| r.commit.subject == "side only"));
    assert_connected(&with_all);
}

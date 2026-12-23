//! Branches, stash, push/pull/fetch against a local bare remote, errors.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use crate::common;

use std::sync::Arc;

use exodus_core::git::{
    GitError, GitOutput, GitRunner, InProgress, LocalRunner, PullMode, Repo, classify,
};

#[test]
fn branch_create_switch_rename_delete() {
    require_git!();
    let sb = common::init();
    sb.commit_file("a.txt", "a\n", "init");
    sb.repo
        .create_branch("feat", None, true)
        .expect("create+switch");
    sb.repo.create_branch("other", None, false).expect("create");
    let list = sb.repo.branches().expect("list");
    assert_eq!(
        list.iter()
            .filter(|b| b.is_current)
            .map(|b| b.name.as_str())
            .collect::<Vec<_>>(),
        ["feat"]
    );
    assert_eq!(
        list.iter().map(|b| b.name.as_str()).collect::<Vec<_>>(),
        ["feat", "main", "other"]
    );
    sb.repo.rename_branch("other", "renamed").expect("rename");
    sb.repo.switch_branch("main").expect("switch");
    sb.repo
        .delete_branch("renamed", false)
        .expect("delete merged");
    // Unmerged branch: protected until forced.
    sb.repo.switch_branch("feat").expect("switch");
    sb.commit_file("b.txt", "b\n", "only on feat");
    sb.repo.switch_branch("main").expect("switch");
    let r = sb.repo.delete_branch("feat", false);
    assert!(matches!(r, Err(GitError::NotMerged(_))), "{r:?}");
    sb.repo.delete_branch("feat", true).expect("force");
    assert_eq!(sb.repo.branches().expect("list").len(), 1);
}

#[test]
fn switching_with_conflicting_local_changes_is_a_conflict() {
    require_git!();
    let sb = common::init();
    sb.commit_file("a.txt", "a\n", "init");
    sb.repo.create_branch("feat", None, true).expect("create");
    sb.commit_file("a.txt", "feat\n", "feat");
    sb.repo.switch_branch("main").expect("switch");
    sb.write("a.txt", "dirty\n");
    let r = sb.repo.switch_branch("feat");
    assert!(matches!(r, Err(GitError::Conflict(_))), "{r:?}");
}

#[test]
fn stash_push_list_diff_apply_pop_drop() {
    require_git!();
    let sb = common::init();
    sb.commit_file("a.txt", "a\n", "init");
    assert!(matches!(
        sb.repo.stash_push(None, false),
        Err(GitError::NothingToDo(_))
    ));
    sb.write("a.txt", "changed\n");
    sb.write("new.txt", "untracked\n");
    sb.repo.stash_push(Some("wip one"), true).expect("push");
    assert_eq!(sb.read("a.txt"), "a\n");
    assert!(!sb.path().join("new.txt").exists());
    let list = sb.repo.stashes().expect("list");
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].index, 0);
    assert!(list[0].message.contains("wip one"), "{}", list[0].message);
    let diff = sb.repo.stash_diff(0).expect("diff");
    let paths: Vec<&str> = diff.iter().map(|f| f.path()).collect();
    assert!(
        paths.contains(&"a.txt") && paths.contains(&"new.txt"),
        "{paths:?}"
    );
    let hash = list[0].hash.clone();
    sb.repo.stash_apply(0, &hash).expect("apply");
    assert_eq!(sb.read("a.txt"), "changed\n");
    assert_eq!(sb.repo.stashes().expect("list").len(), 1);
    sb.git(&["checkout", "--", "a.txt"]);
    sb.git(&["clean", "-fq"]);
    sb.repo.stash_pop(0, &hash).expect("pop");
    assert!(sb.repo.stashes().expect("list").is_empty());
    sb.repo.stash_push(None, false).expect("push again");
    let hash = sb.repo.stashes().expect("list")[0].hash.clone();
    sb.repo.stash_drop(0, &hash).expect("drop");
    assert!(sb.repo.stashes().expect("list").is_empty());
}

#[test]
fn stash_actions_follow_the_hash_not_the_position() {
    require_git!();
    let sb = common::init();
    sb.commit_file("a.txt", "a\n", "init");
    for msg in ["first", "second"] {
        sb.write("a.txt", &format!("{msg}\n"));
        sb.repo.stash_push(Some(msg), false).expect("push");
    }
    // The panel shows the list: {0} = second, {1} = first.
    let seen = sb.repo.stashes().expect("list");
    let second = seen[0].clone();
    // Meanwhile a terminal pushes another stash: second is now {1}.
    sb.write("a.txt", "third\n");
    sb.git(&["stash", "push", "-q", "-m", "third"]);
    sb.repo
        .stash_drop(second.index, &second.hash)
        .expect("drops second");
    let left: Vec<String> = sb
        .repo
        .stashes()
        .expect("list")
        .iter()
        .map(|s| s.message.clone())
        .collect();
    assert!(left.len() == 2 && left[0].contains("third") && left[1].contains("first"));
    // A stash that vanished is an error, and nothing else is touched.
    let r = sb.repo.stash_pop(0, &second.hash);
    assert!(matches!(r, Err(GitError::Stale(_))), "{r:?}");
    assert_eq!(sb.repo.stashes().expect("list").len(), 2);
    assert_eq!(sb.read("a.txt"), "a\n");
}

/// A bare remote plus two clones, with `main` published from `one`.
struct Remote {
    _root: tempfile::TempDir,
    one: Repo,
    two: Repo,
}

fn remote_setup() -> Remote {
    let root = tempfile::TempDir::new().expect("tmp");
    let runner: Arc<LocalRunner> = common::runner();
    let run = |cwd: &std::path::Path, args: &[&str]| {
        let out = runner.run(cwd, args, None).expect("git runs");
        assert!(out.success(), "{args:?}: {}", out.stderr);
    };
    let bare = root.path().join("remote.git");
    std::fs::create_dir(&bare).expect("mkdir");
    run(&bare, &["init", "-q", "--bare", "-b", "main"]);
    let one_dir = root.path().join("one");
    std::fs::create_dir(&one_dir).expect("mkdir");
    run(&one_dir, &["init", "-q", "-b", "main"]);
    run(
        &one_dir,
        &["remote", "add", "origin", bare.to_str().expect("utf8")],
    );
    std::fs::write(one_dir.join("a.txt"), "a\n").expect("write");
    run(&one_dir, &["add", "a.txt"]);
    run(&one_dir, &["commit", "-q", "-m", "init"]);
    let one = Repo::open(runner.clone(), &one_dir).expect("open one");
    one.push(None).expect("first push publishes the branch");
    run(
        root.path(),
        &["clone", "-q", bare.to_str().expect("utf8"), "two"],
    );
    let two = Repo::open(runner, root.path().join("two")).expect("open two");
    Remote {
        _root: root,
        one,
        two,
    }
}

fn commit_in(repo: &Repo, file: &str, content: &str, msg: &str) {
    std::fs::write(repo.root().join(file), content).expect("write");
    repo.run(&["add", file]).expect("add");
    repo.commit(msg, false).expect("commit");
}

#[test]
fn push_sets_upstream_then_fetch_and_pull_follow() {
    require_git!();
    let r = remote_setup();
    let state = r.one.sync_state().expect("state");
    assert_eq!(state.upstream.as_deref(), Some("origin/main"));
    assert_eq!((state.ahead, state.behind), (0, 0));
    commit_in(&r.two, "b.txt", "b\n", "from two");
    r.two.push(None).expect("push two");
    // Not fetched yet: still looks in sync.
    assert_eq!(r.one.sync_state().expect("state").behind, 0);
    r.one.fetch().expect("fetch");
    assert_eq!(r.one.sync_state().expect("state").behind, 1);
    r.one.pull(PullMode::FastForwardOnly).expect("pull");
    let state = r.one.sync_state().expect("state");
    assert_eq!((state.ahead, state.behind), (0, 0));
    assert!(r.one.root().join("b.txt").exists());
    commit_in(&r.one, "c.txt", "c\n", "local");
    assert_eq!(r.one.sync_state().expect("state").ahead, 1);
}

#[test]
fn diverged_branches_reject_ff_and_push_but_rebase_works() {
    require_git!();
    let r = remote_setup();
    commit_in(&r.two, "two.txt", "2\n", "two");
    r.two.push(None).expect("push two");
    commit_in(&r.one, "one.txt", "1\n", "one");
    r.one.fetch().expect("fetch");
    let state = r.one.sync_state().expect("state");
    assert_eq!((state.ahead, state.behind), (1, 1));
    let pull = r.one.pull(PullMode::FastForwardOnly);
    assert!(matches!(pull, Err(GitError::Diverged(_))), "{pull:?}");
    let push = r.one.push(None);
    assert!(matches!(push, Err(GitError::Rejected(_))), "{push:?}");
    r.one.pull(PullMode::Rebase).expect("rebase pull");
    r.one.push(None).expect("push after rebase");
    let state = r.one.sync_state().expect("state");
    assert_eq!((state.ahead, state.behind), (0, 0));
}

#[test]
fn sync_rebases_under_the_remote_and_pushes() {
    require_git!();
    let r = remote_setup();
    commit_in(&r.two, "two.txt", "2\n", "two");
    r.two.push(None).expect("push two");
    commit_in(&r.one, "one.txt", "1\n", "one");
    // Local edit not committed: autostash keeps it.
    std::fs::write(r.one.root().join("a.txt"), "dirty\n").expect("write");
    r.one.sync().expect("sync");
    let state = r.one.sync_state().expect("state");
    assert_eq!((state.ahead, state.behind), (0, 0));
    assert!(r.one.root().join("two.txt").exists());
    let dirty = std::fs::read_to_string(r.one.root().join("a.txt")).expect("read");
    assert_eq!(dirty, "dirty\n");
    assert_eq!(r.one.in_progress().expect("state"), None);
}

#[test]
fn sync_conflict_stops_in_a_rebase_that_continues_or_aborts() {
    require_git!();
    let r = remote_setup();
    commit_in(&r.two, "a.txt", "theirs\n", "two");
    r.two.push(None).expect("push two");
    commit_in(&r.one, "a.txt", "ours\n", "one");
    assert!(r.one.sync().is_err(), "conflict stops the sync");
    assert_eq!(
        r.one.in_progress().expect("state"),
        Some(InProgress::Rebase)
    );
    assert_eq!(r.one.status().expect("status").conflicts.len(), 1);
    // Abort: back to the local commit, nothing pushed.
    r.one.abort_in_progress(InProgress::Rebase).expect("abort");
    assert_eq!(r.one.in_progress().expect("state"), None);
    let mine = std::fs::read_to_string(r.one.root().join("a.txt")).expect("read");
    assert_eq!(mine, "ours\n");
    // Again, now resolving and continuing.
    assert!(r.one.sync().is_err());
    std::fs::write(r.one.root().join("a.txt"), "both\n").expect("write");
    r.one.mark_resolved("a.txt").expect("add");
    r.one
        .continue_in_progress(InProgress::Rebase)
        .expect("continue");
    assert_eq!(r.one.in_progress().expect("state"), None);
    r.one.sync().expect("push after resolving");
    assert_eq!(r.one.sync_state().expect("state").ahead, 0);
}

#[test]
fn slow_operations_run_on_a_worker_thread() {
    require_git!();
    let r = remote_setup();
    commit_in(&r.two, "b.txt", "b\n", "two");
    r.two.push(None).expect("push");
    let mut task = r.one.spawn(|repo| repo.fetch());
    // The caller is free to poll instead of blocking.
    let result = loop {
        if let Some(done) = task.try_take() {
            break done;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    };
    result.expect("fetch in thread");
    assert!(task.try_take().is_none(), "result is delivered once");
    let behind = r
        .one
        .spawn(|repo| repo.sync_state())
        .wait()
        .expect("state")
        .behind;
    assert_eq!(behind, 1);
}

#[test]
fn push_of_a_new_branch_publishes_it() {
    require_git!();
    let r = remote_setup();
    r.one.create_branch("feature", None, true).expect("branch");
    commit_in(&r.one, "f.txt", "f\n", "feature work");
    assert!(r.one.sync_state().expect("state").upstream.is_none());
    r.one.push(Some("origin")).expect("publish");
    assert_eq!(
        r.one.sync_state().expect("state").upstream.as_deref(),
        Some("origin/feature")
    );
    r.two.fetch().expect("fetch");
    let names: Vec<String> = r
        .two
        .branches()
        .expect("branches")
        .into_iter()
        .map(|b| b.name)
        .collect();
    assert!(names.contains(&"origin/feature".to_string()), "{names:?}");
    r.two.switch_remote_branch("origin/feature").expect("track");
    assert!(r.two.root().join("f.txt").exists());
}

#[test]
fn repository_and_executable_errors_are_typed() {
    require_git!();
    let dir = tempfile::TempDir::new().expect("tmp");
    let jail = LocalRunner::new()
        .with_env(
            "GIT_CEILING_DIRECTORIES",
            dir.path().to_str().expect("utf8"),
        )
        .with_env("GIT_CONFIG_GLOBAL", "/dev/null");
    let inside = dir.path().join("plain");
    std::fs::create_dir(&inside).expect("mkdir");
    let r = Repo::open(Arc::new(jail.clone()), &inside);
    assert!(matches!(r, Err(GitError::NotARepository(_))), "{r:?}");
    let r = Repo::open(Arc::new(jail), dir.path().join("missing"));
    assert!(matches!(r, Err(GitError::NotARepository(_))), "{r:?}");
    let ghost = LocalRunner::new().with_program("git-does-not-exist-xyz");
    let r = Repo::open(Arc::new(ghost), dir.path());
    assert!(matches!(r, Err(GitError::GitMissing)), "{r:?}");
}

#[test]
fn classify_maps_remote_messages() {
    let out = |stderr: &str| GitOutput {
        stdout: vec![],
        stderr: stderr.into(),
        code: 1,
    };
    let auth = classify(
        &["push"],
        &out("fatal: Authentication failed for 'https://x/y.git/'"),
    );
    assert!(matches!(auth, GitError::Auth(_)));
    let ssh = classify(&["fetch"], &out("git@host: Permission denied (publickey)."));
    assert!(matches!(ssh, GitError::Auth(_)));
    let prompt = classify(
        &["fetch"],
        &out("fatal: could not read Username: terminal prompts disabled"),
    );
    assert!(matches!(prompt, GitError::Auth(_)));
    let rej = classify(
        &["push"],
        &out(" ! [rejected]   main -> main (fetch first)"),
    );
    assert!(matches!(rej, GitError::Rejected(_)));
    let hook = classify(
        &["push"],
        &out(" ! [remote rejected] main -> main (pre-receive hook declined)"),
    );
    assert!(matches!(hook, GitError::Rejected(_)));
    let other = classify(&["log"], &out("fatal: bad revision"));
    assert!(matches!(other, GitError::Failed { code: 1, .. }));
}

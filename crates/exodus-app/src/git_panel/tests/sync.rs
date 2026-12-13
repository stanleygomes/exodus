//! Histórico paginado e push/pull/divergência com um remoto local.

use super::*;

#[test]
fn historico_paginado() {
    let sb = init();
    sb.commit("a.txt", "a\n", "c0");
    for i in 1..=PAGE + 20 {
        sb.git(&["commit", "-q", "--allow-empty", "-m", &format!("c{i}")]);
    }
    let mut h = History::new();
    let mut cursor = h.take_cursor(0).unwrap();
    let page = sb.repo.log_page(&mut cursor, PAGE, true).unwrap();
    h.push_page(cursor, page);
    assert_eq!(h.commits.len(), PAGE);
    assert_eq!(h.commits[0].commit.subject, format!("c{}", PAGE + 20));
    assert!(h.take_cursor(10).is_none(), "distante do fim não pede");
    let mut cursor = h.take_cursor(PAGE - 1).unwrap();
    let page = sb.repo.log_page(&mut cursor, PAGE, true).unwrap();
    h.push_page(cursor, page);
    assert_eq!(h.commits.len(), PAGE + 21);
    assert!(h.take_cursor(PAGE + 20).is_none(), "acabou");
}

#[test]
fn publicar_puxar_e_divergencia() {
    let remote = TempDir::new().unwrap();
    let r = runner();
    assert!(
        r.run(remote.path(), &["init", "-q", "--bare", "-b", "main"], None)
            .unwrap()
            .success()
    );
    let sb = init();
    sb.commit("a.txt", "a\n", "base");
    let url = remote.path().display().to_string();
    sb.git(&["remote", "add", "origin", &url]);
    run(&sb.repo, &Op::Push).unwrap();
    assert!(
        sb.repo.status().unwrap().branch.upstream.is_some(),
        "publicou"
    );
    let other = TempDir::new().unwrap();
    let out = r
        .run(other.path(), &["clone", "-q", &url, "c"], None)
        .unwrap();
    assert!(out.success(), "{}", out.stderr);
    let clone = Repo::open(runner(), other.path().join("c")).unwrap();
    std::fs::write(other.path().join("c/b.txt"), "b\n").unwrap();
    clone.stage_all().unwrap();
    clone.commit("theirs", false).unwrap();
    run(&clone, &Op::Push).unwrap();
    sb.commit("c.txt", "c\n", "ours");
    let err = run(&sb.repo, &Op::Push).unwrap_err();
    assert!(matches!(err, GitError::Rejected(_)), "{err:?}");
    run(&sb.repo, &Op::Fetch).unwrap();
    let branch = sb.repo.status().unwrap().branch;
    assert_eq!((branch.ahead, branch.behind), (1, 1));
    let err = run(&sb.repo, &Op::Pull(PullMode::FastForwardOnly)).unwrap_err();
    assert_eq!(explain(&err).offer, Offer::Rebase);
    run(&sb.repo, &Op::Pull(PullMode::Rebase)).unwrap();
    run(&sb.repo, &Op::Push).unwrap();
    assert_eq!(sb.read("b.txt"), "b\n");
}

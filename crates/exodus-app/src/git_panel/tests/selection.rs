//! Seleção por linha em vários trechos de uma vez, e o que o painel faz
//! quando a lista de stashes muda debaixo de uma confirmação.

use super::*;

#[test]
fn selecao_por_linha_em_trechos_distintos() {
    let sb = init();
    sb.commit("f.txt", &lines(30, &[]), "base");
    sb.write("f.txt", &lines(30, &[(2, "two"), (25, "twenty five")]));
    let file = file_diff(&sb.repo, "f.txt", &DiffSource::Unstaged)
        .unwrap()
        .unwrap();
    assert_eq!(file.hunks.len(), 2);
    let mut doc = DiffDoc::new(file, DiffSource::Unstaged, Layout::Unified);
    // Só o "two" novo do trecho 1 e só a remoção do "line 25" do trecho 2.
    doc.click(row_of(&doc, "two"), None, false);
    doc.click(row_of(&doc, "line 25"), None, true);
    let picks = doc.picks();
    let hunks: Vec<usize> = picks.iter().map(|(h, _)| *h).collect();
    assert_eq!(hunks, [0, 1]);
    run(
        &sb.repo,
        &Op::Apply {
            file: doc.file.clone(),
            picks,
            action: PatchAction::Stage,
        },
    )
    .unwrap();
    let index = sb.git(&["cat-file", "blob", ":f.txt"]);
    let want: String = lines(30, &[(2, "line 2\ntwo")])
        .lines()
        .filter(|l| *l != "line 25")
        .map(|l| format!("{l}\n"))
        .collect();
    assert_eq!(index, want);
    assert_eq!(
        sb.read("f.txt"),
        lines(30, &[(2, "two"), (25, "twenty five")])
    );
}

#[test]
fn confirmacao_de_stash_fecha_quando_a_lista_muda() {
    use super::super::tasks::closes_confirm;
    use exodus_core::git::StashEntry;
    let entry = |hash: &str| StashEntry {
        index: 0,
        hash: hash.to_owned(),
        timestamp: 0,
        message: String::new(),
    };
    let drop = Op::StashDrop(super::super::ops::StashRef {
        index: 0,
        hash: "a".into(),
    });
    let (old, new) = (vec![entry("a")], vec![entry("b"), entry("a")]);
    assert!(closes_confirm(&old, &new, &drop));
    assert!(!closes_confirm(&old, &old, &drop), "lista igual fica");
    assert!(!closes_confirm(&old, &new, &Op::Fetch), "não é de stash");
}

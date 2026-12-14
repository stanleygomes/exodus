//! A lista de notas pela camada do app, numa pasta temporária: criar,
//! apagar, buscar e a reação ao que muda no disco.

use std::fs;
use std::time::Duration;

use super::state::NotesState;

/// Busca rodando o job na hora (a vista roda no fundo).
fn query(s: &mut NotesState, q: &str) {
    let job = s.set_query(q);
    assert!(s.apply_list(job.run()).unwrap());
}

/// O vigia avisou `paths`; roda a releitura, se pedida (`true`).
fn disk(s: &mut NotesState, paths: &[std::path::PathBuf]) -> bool {
    let job = s.on_disk_change(paths);
    job.map(|j| s.apply_list(j.run()).unwrap()).is_some()
}

fn state() -> (tempfile::TempDir, NotesState) {
    let dir = tempfile::tempdir().unwrap();
    let s = NotesState::open(dir.path().join("notes")).unwrap();
    (dir, s)
}

fn ids(s: &NotesState) -> Vec<String> {
    s.notes().iter().map(|n| n.id.clone()).collect()
}

/// Espera o relógio do sistema de arquivos andar (mtime em ordem).
fn tick_fs() {
    std::thread::sleep(Duration::from_millis(15));
}

#[test]
fn criar_vazia_e_apagar_para_a_lixeira() {
    let (dir, mut s) = state();
    let a = s.create("Nota").unwrap();
    tick_fs();
    let b = s.create("Nota").unwrap();
    assert_eq!(a, dir.path().join("notes/Nota.md"));
    assert_eq!(b, dir.path().join("notes/Nota 2.md"));
    assert_eq!(fs::read_to_string(&a).unwrap(), "", "nasce vazia");
    assert_eq!(ids(&s), ["Nota 2", "Nota"], "mais recente primeiro");

    assert_eq!(s.delete("Nota 2").unwrap(), b);
    assert_eq!(ids(&s), ["Nota"]);
    let trash = dir.path().join("notes/.trash");
    assert_eq!(fs::read_dir(trash).unwrap().count(), 1);
}

#[test]
fn busca_filtra_por_titulo_e_conteudo() {
    let (_d, mut s) = state();
    let a = s.create("Compras").unwrap();
    fs::write(&a, "Compras\n\nleite e pão\n").unwrap();
    let b = s.create("Ideias").unwrap();
    fs::write(&b, "# Ideias\n").unwrap();
    query(&mut s, "pão");
    assert_eq!(ids(&s), ["Compras"]);
    query(&mut s, "ideias");
    assert_eq!(ids(&s), ["Ideias"]);
    query(&mut s, "");
    assert_eq!(s.notes().len(), 2);
}

#[test]
fn save_da_aba_atualiza_so_a_entrada_sem_reler() {
    let (dir, mut s) = state();
    let a = s.create("A").unwrap();
    tick_fs();
    s.create("B").unwrap();
    tick_fs();
    fs::write(&a, "Mercado\n\nleite").unwrap();
    // Uma nota que só existe no disco não aparece: ninguém varreu a pasta.
    fs::write(dir.path().join("notes/fora.md"), "Fora\n").unwrap();
    let tmp = dir.path().join("notes/.A.md.exodus-1");
    assert!(!disk(&mut s, &[tmp, a]), "nomeada: sem releitura");
    assert_eq!(ids(&s), ["A", "B"], "a salva sobe");
    assert_eq!(s.notes()[0].title, "Mercado");
    assert_eq!(s.notes()[0].preview, "leite");
    assert!(disk(&mut s, &[]), "vigia sem nomes: relê tudo");
    assert_eq!(s.notes().len(), 3);
}

#[test]
fn apagada_fora_sai_da_lista() {
    let (_d, mut s) = state();
    let a = s.create("A").unwrap();
    fs::remove_file(&a).unwrap();
    assert!(!disk(&mut s, &[a]));
    assert!(s.notes().is_empty());
}

#[test]
fn leitura_velha_da_lista_e_descartada() {
    let (_d, mut s) = state();
    s.create("A").unwrap();
    let old = s.set_query("zzz");
    let new = s.set_query("");
    assert!(
        !s.apply_list(old.run()).unwrap(),
        "busca anterior chegou tarde"
    );
    assert!(s.apply_list(new.run()).unwrap());
    assert_eq!(s.notes().len(), 1);
}

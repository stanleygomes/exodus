//! Notas pela camada do app, numa pasta temporária: criar, renomear,
//! apagar, buscar, autosave, recarga externa e conflito.

use std::fs;
use std::time::Duration;

use exodus_core::notes::{AUTOSAVE_DELAY, ManualClock, Resolution, SaveOutcome};

use super::state::{DiskChange, NotesState};

/// Busca rodando o job na hora (a vista roda no fundo).
fn query<C: exodus_core::notes::Clock + Clone>(s: &mut NotesState<C>, q: &str) {
    let job = s.set_query(q);
    assert!(s.apply_list(job.run()).unwrap());
}

/// O vigia avisou `paths`; devolve a mudança e roda a releitura, se
/// pedida (`true`).
fn disk<C: exodus_core::notes::Clock + Clone>(
    s: &mut NotesState<C>,
    paths: &[std::path::PathBuf],
) -> (DiskChange, bool) {
    let (change, job) = s.on_disk_change(paths).unwrap();
    let relisted = job.map(|j| s.apply_list(j.run()).unwrap()).is_some();
    (change, relisted)
}

fn state() -> (tempfile::TempDir, ManualClock, NotesState<ManualClock>) {
    let dir = tempfile::tempdir().unwrap();
    let clock = ManualClock::new();
    let s = NotesState::open(dir.path().join("notes"), clock.clone()).unwrap();
    (dir, clock, s)
}

fn ids<C: exodus_core::notes::Clock + Clone>(s: &NotesState<C>) -> Vec<String> {
    s.notes().iter().map(|n| n.id.clone()).collect()
}

/// Espera o relógio do sistema de arquivos andar (mtime em ordem).
fn tick_fs() {
    std::thread::sleep(Duration::from_millis(15));
}

#[test]
fn criar_renomear_e_apagar_para_a_lixeira() {
    let (dir, _, mut s) = state();
    let a = s.create("Compras").unwrap();
    tick_fs();
    let b = s.create("Ideias").unwrap();
    assert_eq!(ids(&s), [b.clone(), a.clone()], "mais recente primeiro");
    assert_eq!(s.current_id(), Some(b.as_str()), "a criada abre");

    let (new_id, text) = s.rename(&b, "Projetos").unwrap();
    assert_eq!(s.current_id(), Some(new_id.as_str()));
    assert!(text.unwrap().starts_with("# Projetos"));
    assert!(ids(&s).contains(&new_id) && !ids(&s).contains(&b));
    let (other, text) = s.rename(&a, "Mercado").unwrap();
    assert_eq!(text, None, "renomear outra não mexe na aberta");

    s.delete(&new_id).unwrap();
    assert_eq!(s.current_id(), None);
    assert_eq!(ids(&s), [other]);
    let trash = dir.path().join("notes/.trash");
    assert_eq!(fs::read_dir(trash).unwrap().count(), 1);
}

#[test]
fn busca_filtra_por_titulo_e_conteudo() {
    let (_d, _, mut s) = state();
    let a = s.create("Compras").unwrap();
    s.edit("# Compras\n\nleite e pão\n");
    s.flush().unwrap();
    let b = s.create("Ideias").unwrap();
    query(&mut s, "pão");
    assert_eq!(ids(&s), [a]);
    query(&mut s, "ideias");
    assert_eq!(ids(&s), [b]);
    query(&mut s, "");
    assert_eq!(s.notes().len(), 2);
}

#[test]
fn autosave_espera_o_debounce_e_troca_de_nota_salva() {
    let (dir, clock, mut s) = state();
    let a = s.create("A").unwrap();
    let path = dir.path().join(format!("notes/{a}.md"));
    s.edit("# A\n\num");
    assert_eq!(s.tick().unwrap(), SaveOutcome::Waiting);
    clock.advance(AUTOSAVE_DELAY);
    assert_eq!(s.tick().unwrap(), SaveOutcome::Saved);
    assert_eq!(fs::read_to_string(&path).unwrap(), "# A\n\num");

    s.edit("# A\n\ndois");
    let b = s.create("B").unwrap();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "# A\n\ndois",
        "flush ao trocar"
    );
    s.edit("# B\n\nao fechar");
    drop(s);
    let b_text = fs::read_to_string(dir.path().join(format!("notes/{b}.md"))).unwrap();
    assert_eq!(b_text, "# B\n\nao fechar", "flush ao fechar o app");
}

#[test]
fn recarga_externa_sem_edicao_local() {
    let (dir, _, mut s) = state();
    let a = s.create("A").unwrap();
    let path = dir.path().join(format!("notes/{a}.md"));
    assert_eq!(disk(&mut s, &[]).0, DiskChange::None, "eco do próprio save");
    fs::write(&path, "# A\n\nde fora").unwrap();
    assert_eq!(
        disk(&mut s, &[]).0,
        DiskChange::Reloaded("# A\n\nde fora".into())
    );
    assert_eq!(s.current().unwrap().content(), "# A\n\nde fora");
    fs::remove_file(&path).unwrap();
    assert_eq!(disk(&mut s, &[]).0, DiskChange::Removed);
    assert_eq!(s.current_id(), None);
}

#[test]
fn conflito_manter_a_minha_ou_usar_a_do_disco() {
    let (dir, clock, mut s) = state();
    let a = s.create("A").unwrap();
    let path = dir.path().join(format!("notes/{a}.md"));
    s.edit("# A\n\nminha");
    fs::write(&path, "# A\n\ndisco").unwrap();
    assert_eq!(disk(&mut s, &[]).0, DiskChange::Conflict);
    clock.advance(AUTOSAVE_DELAY);
    assert_eq!(s.tick().unwrap(), SaveOutcome::Conflict, "não sobrescreve");
    assert_eq!(fs::read_to_string(&path).unwrap(), "# A\n\ndisco");
    assert!(matches!(
        s.rename(&a, "X"),
        Err(exodus_core::notes::NoteError::Conflict)
    ));

    assert_eq!(s.resolve(Resolution::KeepMine).unwrap(), None);
    assert_eq!(fs::read_to_string(&path).unwrap(), "# A\n\nminha");

    s.edit("# A\n\nminha 2");
    fs::write(&path, "# A\n\ndisco 2").unwrap();
    assert_eq!(disk(&mut s, &[]).0, DiskChange::Conflict);
    let text = s.resolve(Resolution::UseDisk).unwrap();
    assert_eq!(text.as_deref(), Some("# A\n\ndisco 2"));
    assert!(!s.current().unwrap().is_dirty());
}

#[test]
fn conflito_nao_se_perde_ao_trocar_voltar_ou_fechar() {
    let (dir, _, mut s) = state();
    let a = s.create("A").unwrap();
    let b = s.create("B").unwrap();
    s.select(&a).unwrap();
    let path = dir.path().join(format!("notes/{a}.md"));
    s.edit("# A\n\nminha");
    fs::write(&path, "# A\n\ndisco").unwrap();
    assert_eq!(disk(&mut s, &[]).0, DiskChange::Conflict);
    assert!(s.select(&b).is_err(), "trocar com conflito recusa");
    assert!(s.close().is_err(), "voltar com conflito recusa");
    assert_eq!(s.current_id(), Some(a.as_str()));
    drop(s);
    let rescued = fs::read_dir(dir.path().join("notes"))
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| p.to_string_lossy().contains("conflito"))
        .expect("cópia da edição local");
    assert_eq!(fs::read_to_string(rescued).unwrap(), "# A\n\nminha");
    assert_eq!(fs::read_to_string(&path).unwrap(), "# A\n\ndisco");
}

#[test]
fn eco_do_save_nao_rele_a_lista_e_atualiza_so_a_entrada() {
    let (dir, clock, mut s) = state();
    let a = s.create("A").unwrap();
    tick_fs();
    let b = s.create("B").unwrap();
    s.select(&a).unwrap();
    s.edit("# A nova\n\ncorpo");
    clock.advance(AUTOSAVE_DELAY);
    assert_eq!(s.tick().unwrap(), SaveOutcome::Saved);
    assert_eq!(ids(&s), [a.clone(), b.clone()], "a salva sobe sem reler");
    assert_eq!(s.notes()[0].title, "A nova");
    // Uma nota que só existe no disco não aparece: ninguém varreu a pasta.
    fs::write(dir.path().join("notes/fora.md"), "# Fora\n").unwrap();
    let own = dir.path().join(format!("notes/{a}.md"));
    let tmp = dir.path().join("notes/.tmp-1-0");
    assert_eq!(disk(&mut s, &[tmp, own]), (DiskChange::None, false), "eco");
    assert_eq!(s.notes().len(), 2);
    let other = dir.path().join("notes/fora.md");
    assert_eq!(disk(&mut s, &[other]), (DiskChange::None, true));
    assert_eq!(s.notes().len(), 3, "outra nota mudou: releu no job");
}

#[test]
fn leitura_velha_da_lista_e_descartada() {
    let (_d, _, mut s) = state();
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

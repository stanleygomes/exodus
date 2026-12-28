use super::cron::When;
use super::routine::{RoutineStore, slug, valid_id};
use super::*;

#[test]
fn rotina_le_e_grava_o_mesmo() {
    let text = "name = \"Resumo\"\ncron = \"0  9 * * 1-5\"\nprompt = \"faz\"\n";
    let r = Routine::parse("resumo", text).unwrap();
    assert_eq!(r.when.text(), "0 9 * * 1-5");
    assert!(r.enabled);
    let back = Routine::parse("resumo", &r.to_toml()).unwrap();
    assert_eq!(back, r);
    let once = Routine::parse("x", "at = \"2026-12-29 09:00\"\nprompt = \"p\"").unwrap();
    assert_eq!(once.when, When::Once("2026-12-29 09:00".into()));
    assert_eq!(once.name, "x");
    for bad in [
        "prompt = \"p\"",
        "cron = \"0 9 * * *\"",
        "cron = \"x\"\nprompt = \"p\"",
    ] {
        assert!(Routine::parse("x", bad).is_err(), "{bad}");
    }
}

#[test]
fn pasta_lista_grava_e_apaga() {
    let tmp = tempfile::tempdir().unwrap();
    let store = RoutineStore::new(tmp.path().to_owned());
    assert!(store.list().routines.is_empty());
    let id = store.fresh_id("Resumo da manhã!");
    assert_eq!(id, "resumo-da-manha");
    let r = Routine {
        id: id.clone(),
        name: "Resumo da manhã!".into(),
        when: When::once("2026-12-29 09:00").unwrap(),
        prompt: "faz".into(),
        enabled: true,
    };
    store.save(&r).unwrap();
    assert_eq!(store.fresh_id("Resumo da manhã"), "resumo-da-manha-2");
    std::fs::write(tmp.path().join("quebrada.toml"), "nada").unwrap();
    let list = store.list();
    assert_eq!(list.routines, std::slice::from_ref(&r));
    assert_eq!(list.broken.len(), 1);
    assert_eq!(store.get(&id).unwrap(), r);
    store.remove(&id).unwrap();
    assert!(matches!(store.get(&id), Err(MosesError::NoRoutine(_))));
}

#[test]
fn id_vira_unidade() {
    assert_eq!(slug("  Ação -- Já  "), "acao-ja");
    assert!(valid_id("a-1"));
    assert!(!valid_id("A"));
    assert!(!valid_id("../x"));
    assert!(!valid_id(""));
}

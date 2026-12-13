use super::*;

#[test]
fn locale_posix_escolhe_o_catalogo() {
    let pt = Locale::from_tag("pt-BR").unwrap();
    assert_eq!(Locale::from_posix("pt_BR.UTF-8"), pt);
    assert_eq!(Locale::from_posix("pt_PT.UTF-8"), pt);
    assert_eq!(Locale::from_posix("pt"), pt);
    assert_eq!(Locale::from_posix("en_US.UTF-8"), Locale::ENGLISH);
    assert_eq!(Locale::from_posix("de_DE@euro"), Locale::ENGLISH);
    assert_eq!(Locale::from_posix("C"), Locale::ENGLISH);
    assert_eq!(Locale::from_posix(""), Locale::ENGLISH);
}

#[test]
fn configuracao_explicita_vence_o_sistema() {
    assert_eq!(Locale::resolve("en"), Locale::ENGLISH);
    assert_eq!(Locale::resolve("pt-BR").tag(), "pt-BR");
}

#[test]
fn preenche_os_campos() {
    assert_eq!(fill("{a} e {b}", &[("a", &1), ("b", &"x")]), "1 e x");
    assert_eq!(fill("sem {nada}", &[]), "sem {nada}");
    assert_eq!(fill("aberto {", &[]), "aberto {");
}

#[test]
fn chaves_ordenadas_e_unicas() {
    assert!(KEYS.windows(2).all(|w| w[0] < w[1]));
    for (i, k) in KEYS.iter().enumerate() {
        assert_eq!(find(k), Some(i), "{k}");
    }
    assert_eq!(find("nao.existe"), None);
}

#[test]
fn plurais_seguem_a_regra_de_cada_idioma() {
    let pt = Locale::from_tag("pt-BR").unwrap();
    let en = Locale::ENGLISH;
    let need = plural_key("agent.need_you");
    assert_eq!(plural_in(en, need, 1, &[]), "1 needs you");
    assert_eq!(plural_in(en, need, 2, &[]), "2 need you");
    assert_eq!(plural_in(en, need, 0, &[]), "0 need you");
    assert_eq!(plural_in(pt, need, 1, &[]), "1 precisa de você");
    assert_eq!(plural_in(pt, need, 2, &[]), "2 precisam de você");
    // CLDR pt: 0 e 1 são singulares; en: só 1.
    assert_eq!(plural_in(pt, need, 0, &[]), "0 precisa de você");
    let days = plural_key("time.days");
    assert_eq!(plural_in(en, days, 1, &[]), "1 day");
    assert_eq!(plural_in(pt, days, 3, &[]), "3 dias");
}

#[test]
fn plural_com_outros_campos() {
    let en = Locale::ENGLISH;
    let fails = plural_key("terminal.failures");
    let text = plural_in(en, fails, 3, &[("reason", &"down")]);
    assert_eq!(text, "down (3 failures in a row)");
}

#[test]
fn tempo_relativo_nos_dois_idiomas() {
    let pt = Locale::from_tag("pt-BR").unwrap();
    let ago = key("time.ago");
    let minutes = plural_key("time.minutes");
    let one_min = plural_in(Locale::ENGLISH, minutes, 1, &[]);
    assert_eq!(
        fill(text_in(Locale::ENGLISH, ago), &[("time", &one_min)]),
        "1 min ago"
    );
    let one_min = plural_in(pt, minutes, 1, &[]);
    assert_eq!(fill(text_in(pt, ago), &[("time", &one_min)]), "há 1 min");
}

#[test]
fn lista_em_prosa() {
    let items = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    assert_eq!(join_and(&items(&[])), "");
    assert_eq!(join_and(&items(&["a"])), "a");
    // Testes da lib rodam em pt-BR.
    assert_eq!(join_and(&items(&["a", "b", "c"])), "a, b e c");
}

#[test]
fn nome_de_cada_idioma_no_proprio_idioma() {
    let name = key("meta.language_name");
    let names: Vec<&str> = Locale::all().map(|l| text_in(l, name)).collect();
    assert_eq!(names, ["English", "Português (Brasil)"]);
}

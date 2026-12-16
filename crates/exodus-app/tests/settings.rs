//! Configurações (M7) sem janela: a mesma ida e volta que a janela faz
//! (cada controle é um `Edit` aplicado na `Store`, que grava pelo
//! `ConfigWatcher`), o `[keybindings]` virando o mapa ativo e a lista da
//! tela Atalhos, e fonte/tema chegando a um terminal aberto num rex
//! server isolado (nunca o do dono).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

mod support;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use exodus_app::connection::{self, Applied, Pick, apply};
use exodus_app::settings::edit::{Edit, apply as apply_edit};
use exodus_app::settings::look::{Look, adopt_theme, keep_client_theme};
use exodus_app::settings::shortcuts::{issue_text, rows};
use exodus_app::settings::store::Store;
use exodus_app::settings::themes::{Catalog, LIGHT, exodus_light};
use exodus_app::terminal_view::font::TermFont;
use exodus_core::config::{CardSide, Config, CursorStyle, Paths, Section, ThemeMode};
use exodus_core::keymap::{Action, Key, reference_text};
use exodus_proto::{OwnMode, ThemeColors};
use exodus_term::{Rgb, Term};
use support::{RexServer, TIMEOUT, block_on};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("exodus-m7-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

const HAND: &str = "# meu config, escrito à mão\n\
                    [terminal]\n\
                    font_size = 15 # grande\n\
                    estranho = 1\n";

/// O arquivo depois das edições: comentários e desconhecido preservados,
/// só o que difere do padrão.
fn assert_only_changes(text: &str) {
    assert!(text.starts_with("# meu config, escrito à mão\n"), "{text}");
    assert!(text.contains("font_size = 16"), "{text}");
    assert!(
        text.contains("estranho = 1"),
        "desconhecido preservado: {text}"
    );
    assert!(text.contains("dark_theme = \"Paper Dark\""), "{text}");
    assert!(text.contains("cursor_style = \"bar\""), "{text}");
    for default in ["mode", "light_theme", "glass", "cursor_blink", "[power]"] {
        assert!(!text.contains(default), "padrão {default} gravado: {text}");
    }
}

#[test]
fn ida_e_volta_pela_janela_grava_so_o_diferente() {
    let dir = temp_dir("roundtrip");
    let paths = Paths::under(&dir);
    std::fs::create_dir_all(paths.config_dir()).unwrap();
    std::fs::write(paths.config_file(), HAND).unwrap();
    let (mut store, rx) = Store::open(Some(paths.clone()));
    let rx = rx.expect("vigia de pé");
    assert_eq!(store.config().terminal.font_size, 15.0);
    assert_eq!(store.warnings().len(), 1, "campo desconhecido avisado");
    let reference = std::fs::read_to_string(paths.keybindings_reference()).unwrap();
    assert_eq!(
        reference,
        reference_text(),
        "referência gravada na abertura"
    );

    // O que a janela faz: tema escuro na galeria, + na fonte, cursor barra.
    let mut changed = Vec::new();
    for edit in [
        Edit::DarkTheme("Paper Dark".into()),
        Edit::FontSize(1.0),
        Edit::Cursor(CursorStyle::Bar),
    ] {
        changed.extend(store.edit(|c| apply_edit(&edit, c)));
    }
    assert_eq!(
        changed,
        [Section::Appearance, Section::Terminal, Section::Terminal]
    );
    let text = std::fs::read_to_string(paths.config_file()).unwrap();
    assert_only_changes(&text);
    assert_eq!(Config::load(&paths).unwrap().config, *store.config());
    assert!(
        rx.recv_timeout(Duration::from_millis(400)).is_err(),
        "gravação da janela não volta como edição externa"
    );

    // Edição à mão depois: chega pelo vigia e troca o mapa ativo.
    let hand = format!("{text}\n[keybindings]\n\"ctrl+shift+y\" = \"tab.new\"\n");
    std::fs::write(paths.config_file(), hand).unwrap();
    let change = rx.recv_timeout(TIMEOUT).expect("edição externa");
    assert_eq!(store.external(change), [Section::Keybindings]);
    let y = Key::parse("ctrl+shift+y").unwrap();
    assert_eq!(store.keymap().lookup(&y), Some(Action::TabNew));
    drop(store);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Valores inválidos escritos à mão: fora da faixa e com erro de digitação.
const INVALID: &str = "[terminal]\nfont_size = 80\ncursor_style = \"Bloc\"\n";

#[test]
fn gravacoes_do_app_nao_apagam_edicoes_a_mao() {
    use exodus_app::workspace::order::SortPrefs;
    use exodus_core::hosts::{Host, HostCache};
    use exodus_core::sort::SortMode;

    let dir = temp_dir("invalid");
    let paths = Paths::under(&dir);
    std::fs::create_dir_all(paths.config_dir()).unwrap();
    std::fs::write(paths.config_file(), INVALID).unwrap();
    let (mut store, rx) = Store::open(Some(paths.clone()));
    let rx = rx.expect("vigia de pé");
    assert_eq!(store.warnings().len(), 2);
    let survived = |what: &str| {
        let text = std::fs::read_to_string(paths.config_file()).unwrap();
        assert!(text.starts_with(INVALID), "{what} apagou: {text}");
        text
    };
    // Painel (lado do cartão), lateral (ordenação) e hosts_changed (lista).
    store.edit(|c| c.panel.card = CardSide::Bottom);
    survived("painel");
    let prefs = SortPrefs {
        tabs: SortMode::Name,
        ..SortPrefs::default()
    };
    store.edit(|c| prefs.write_to(&mut c.sessions));
    survived("lateral");
    let cache = HostCache {
        hosts: vec![Host {
            id: "host:1".into(),
            label: "vps".into(),
            endpoints: vec!["vps.example.ts.net".into()],
            ..Host::default()
        }],
        hash: Some("h1".into()),
        this_machine_label: "desktop".into(),
    };
    store.edit(|c| c.hosts = cache);
    let text = survived("hosts_changed");
    assert!(text.contains("card = \"bottom\"") && text.contains("sort_tabs = \"name\""));
    assert!(text.contains("label = \"vps\""), "{text}");
    assert!(text.contains("this_machine_label = \"desktop\""), "{text}");

    // Edição à mão em outra seção logo antes de uma gravação do app.
    std::fs::write(
        paths.config_file(),
        format!("{text}\n[power]\ninhibit_lid = true\n"),
    )
    .unwrap();
    store.edit(|c| c.panel.card = CardSide::Left);
    let text = survived("gravação logo depois da edição à mão");
    assert!(text.contains("inhibit_lid = true") && text.contains("card = \"left\""));
    let change = loop {
        let c = rx.recv_timeout(TIMEOUT).expect("edição à mão avisada");
        if c.config.power.inhibit_lid {
            break c;
        }
    };
    store.external(change);
    assert!(store.config().power.inhibit_lid);
    assert_eq!(store.config().panel.card, CardSide::Left);
    drop(store);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn keybindings_sobrescreve_none_desliga_e_conflito_aparece() {
    let text = "[keybindings]\n\
                \"ctrl+shift+t\" = \"tab.close\"\n\
                \"alt+1\" = \"none\"\n\
                \"ctrl+alt+x\" = \"copy\"\n\
                \"Ctrl+Alt+X\" = \"paste\"\n\
                \"ctrl+shift+q\" = \"voar\"\n";
    let config = Config::parse(text).unwrap().config;
    let store = Store::in_memory(config, None);
    let km = store.keymap();
    let key = |k: &str| Key::parse(k).unwrap();
    assert_eq!(km.lookup(&key("ctrl+shift+t")), Some(Action::TabClose));
    assert_eq!(
        km.lookup(&key("alt+1")),
        None,
        "none libera para o terminal"
    );
    assert_eq!(
        km.lookup(&key("ctrl+alt+x")),
        None,
        "conflito: nenhuma vence"
    );
    assert_eq!(store.problem_count(), 2, "conflito + ação desconhecida");
    let issues: Vec<String> = store.issues().iter().map(issue_text).collect();
    assert!(
        issues.iter().any(|i| i.starts_with("Ctrl+Alt+X:")),
        "{issues:?}"
    );
    assert!(issues.iter().any(|i| i.contains("voar")), "{issues:?}");
    let list = rows(km);
    let close = list
        .iter()
        .find(|r| r.key.as_deref() == Some("Ctrl+Shift+T"))
        .unwrap();
    assert!(close.customized && close.action == Action::TabClose);
    assert_eq!(close.toml, "\"ctrl+shift+t\" = \"tab.close\"");
}

/// Aplica eventos do stream (com o tema do client por cima) até `done`.
fn pump(
    stream: &exodus_proto::DataStream,
    term: &mut Term,
    theme: Option<&exodus_term::Theme>,
    mut done: impl FnMut(&mut Term, Applied) -> bool,
) {
    let rx = stream.events();
    let deadline = Instant::now() + TIMEOUT;
    loop {
        assert!(Instant::now() < deadline, "tempo esgotado");
        match rx.try_recv() {
            Ok(ev) => {
                let applied = apply(term, ev).unwrap();
                keep_client_theme(term, applied, theme).unwrap();
                if done(term, applied) {
                    return;
                }
            }
            Err(_) => std::thread::sleep(Duration::from_millis(5)),
        }
    }
}

#[test]
fn fonte_e_tema_refletem_no_terminal_aberto() {
    let server = RexServer::start();
    let control = block_on(connection::connect(server.endpoint.clone(), None)).unwrap();
    let pick = Pick {
        session: None,
        shell_options: Some(serde_json::json!({ "shell": "/bin/sh", "login": false })),
    };
    let target = block_on(connection::open(&control, &pick)).unwrap();
    let stream = block_on(connection::open_stream(&control, &target)).unwrap();
    let mut term = Term::new(80, 24, 1_000_000).unwrap();
    pump(&stream, &mut term, None, |_, a| {
        matches!(a, Applied::Size { .. })
    });

    // Na janela: modo Claro e fonte maior.
    let mut store = Store::in_memory(Config::default(), None);
    store.edit(|c| apply_edit(&Edit::Mode(ThemeMode::Light), c));
    store.edit(|c| apply_edit(&Edit::FontSize(4.0), c));
    // O caminho do `Root::apply_look` → `TerminalView::set_look`, sem GPUI:
    // a fonte de cada terminal e o tema adotado no motor.
    let look = Look::resolve(store.config(), true, &Catalog::default());
    assert_eq!(look.theme.name, LIGHT);
    let font = TermFont::for_look(&look, "Mono X", 0.0);
    assert_eq!((font.family.as_ref(), font.size), ("Mono X", 18.0));
    let mut theme = None;
    assert!(adopt_theme(&mut term, &mut theme, &look).unwrap());
    assert!(
        !adopt_theme(&mut term, &mut theme, &look).unwrap(),
        "igual: nada"
    );
    let light = exodus_light();
    let frame = term.frame().unwrap();
    assert_eq!(frame.background(), light.background);
    assert_eq!(frame.foreground(), light.foreground);
    assert_eq!(term.palette_color(1).unwrap(), light.color(1).unwrap());

    // Outro client (dono do bloco) manda o tema dele: o do config vence.
    block_on(control.own_block(
        &target.session,
        std::slice::from_ref(&target.block),
        OwnMode::Take,
    ))
    .unwrap();
    let red = ThemeColors {
        background: "#ff0000".into(),
        ..ThemeColors::default()
    };
    block_on(control.set_theme(&target.session, &target.block, &red)).unwrap();
    let mut seen = false;
    pump(&stream, &mut term, theme.as_ref(), |_, a| {
        seen = a == Applied::Theme;
        seen
    });
    assert!(seen);
    let frame = term.frame().unwrap();
    assert_eq!(frame.background(), light.background);
    assert_ne!(frame.background(), Rgb::new(0xff, 0, 0));
}

#[test]
fn tema_do_lado_fora_da_tela_tambem_troca_o_modo() {
    use exodus_core::config::ThemeMode;
    let mut c = Config::default();
    assert_eq!(c.appearance.mode, ThemeMode::Auto);
    apply_edit(&Edit::ShowTheme("Paper".into(), false), &mut c);
    assert_eq!(
        (c.appearance.light_theme.as_str(), c.appearance.mode),
        ("Paper", ThemeMode::Light)
    );
    apply_edit(&Edit::ShowTheme("Slate".into(), true), &mut c);
    assert_eq!(
        (c.appearance.dark_theme.as_str(), c.appearance.mode),
        ("Slate", ThemeMode::Dark)
    );
}

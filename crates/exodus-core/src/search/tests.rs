use std::time::Instant;

use super::*;

fn tab(id: &str, name: &str, title: &str, folder: &str) -> TabInfo {
    TabInfo {
        id: id.into(),
        name: name.into(),
        title: title.into(),
        folder: folder.into(),
        session: "work".into(),
        host: "home".into(),
        ..TabInfo::default()
    }
}

fn spans(hit: &Hit, field: FieldKind) -> Vec<(usize, usize)> {
    hit.matches
        .iter()
        .filter(|m| m.field == field)
        .flat_map(|m| m.ranges.iter().map(|r| (r.start, r.end)))
        .collect()
}

fn ids(hits: &[Hit]) -> Vec<&str> {
    hits.iter().map(|h| h.id.as_str()).collect()
}

#[test]
fn word_prefix_beats_inside_and_subsequence() {
    let index = Index::new(vec![
        Item::tab(&tab("sub", "c-o-d-e", "", "")),
        Item::tab(&tab("mid", "decoder", "", "")),
        Item::tab(&tab("pre", "code", "", "")),
    ]);
    let r = index.search("cod", 10);
    assert_eq!(ids(&r.tabs_and_sessions), ["pre", "mid", "sub"]);
    let r = index.search("code", 10);
    assert_eq!(ids(&r.tabs_and_sessions), ["pre", "mid", "sub"]);
}

#[test]
fn title_weighs_more_than_content_and_folder() {
    let index = Index::new(vec![
        Item::note("body", "Groceries", "remember to deploy the thing"),
        Item::note("title", "Deploy plan", "nothing here"),
        Item::tab(&tab("folder", "a", "b", "/srv/deploy")),
        Item::tab(&tab("name", "deploy", "b", "/srv/x")),
    ]);
    let r = index.search("deploy", 10);
    assert_eq!(ids(&r.notes), ["title", "body"]);
    assert_eq!(ids(&r.tabs_and_sessions), ["name", "folder"]);
}

#[test]
fn agent_and_attention_give_a_small_bonus() {
    let plain = tab("plain", "api", "", "");
    let agent = TabInfo {
        id: "agent".into(),
        agent: Some("claude".into()),
        ..plain.clone()
    };
    let attn = TabInfo {
        id: "attn".into(),
        attention: true,
        ..plain.clone()
    };
    let index = Index::new(vec![Item::tab(&plain), Item::tab(&agent), Item::tab(&attn)]);
    let r = index.search("api", 10);
    assert_eq!(ids(&r.tabs_and_sessions), ["agent", "attn", "plain"]);
    let name_over_bonus = Item::tab(&tab("z", "other", "", "api"));
    let index = Index::new(vec![Item::tab(&attn), name_over_bonus]);
    assert_eq!(ids(&index.search("api", 10).tabs_and_sessions)[0], "attn");
}

#[test]
fn every_word_must_match() {
    let index = Index::new(vec![
        Item::tab(&tab("a", "server", "logs", "/srv")),
        Item::tab(&tab("b", "server", "", "/srv")),
    ]);
    assert_eq!(ids(&index.search("serv logs", 10).tabs_and_sessions), ["a"]);
    assert!(index.search("serv zzz", 10).tabs_and_sessions.is_empty());
}

#[test]
fn results_are_grouped_and_limited() {
    let mut items = vec![
        Item::session("s1", "work", "home"),
        Item::note("n1", "work log", "x"),
    ];
    items.extend((0..5).map(|i| Item::tab(&tab(&format!("t{i}"), "work", "", ""))));
    let r = Index::new(items).search("work", 3);
    assert_eq!(r.tabs_and_sessions.len(), 3);
    assert_eq!(r.notes.len(), 1);
    assert_eq!(r.notes[0].kind, ItemKind::Note);
    assert!(r.tabs_and_sessions.iter().any(|h| h.id == "s1"));
}

#[test]
fn ranges_cover_the_matched_text() {
    let index = Index::new(vec![Item::tab(&tab("a", "My Server", "", "/home/proj"))]);
    let hit = &index.search("serv proj", 10).tabs_and_sessions[0];
    assert_eq!(spans(hit, FieldKind::Name), [(3, 7)]);
    assert_eq!(spans(hit, FieldKind::Folder), [(6, 10)]);
    let hit = &Index::new(vec![Item::tab(&tab("a", "abcde", "", ""))])
        .search("ace", 1)
        .tabs_and_sessions[0];
    assert_eq!(hit.matches[0].ranges, vec![0..1, 2..3, 4..5]);
}

#[test]
fn case_and_accents_do_not_break_ranges() {
    let index = Index::new(vec![Item::note("n", "Ação Rápida", "Café com LEITE")]);
    let hit = &index.search("rápida leite", 5).notes[0];
    assert_eq!(spans(hit, FieldKind::Title), [(7, 14)]);
    assert_eq!(spans(hit, FieldKind::Content), [(10, 15)]);
}

#[test]
fn note_content_is_not_fuzzy() {
    let index = Index::new(vec![Item::note("n", "T", "c-o-d-e")]);
    assert!(index.search("code", 5).notes.is_empty());
}

#[test]
fn replace_kind_swaps_only_that_kind() {
    let mut index = Index::new(vec![
        Item::session("s", "alpha", "h"),
        Item::note("n1", "alpha", ""),
    ]);
    index.replace_kind(ItemKind::Note, vec![Item::note("n2", "beta", "")]);
    assert_eq!(index.len(), 2);
    assert!(index.search("alpha", 5).notes.is_empty());
    assert_eq!(ids(&index.search("beta", 5).notes), ["n2"]);
    assert_eq!(index.search("", 5).tabs_and_sessions.len(), 1);
}

/// Order-of-magnitude check: the goal is ~2 ms per key at 10k items in
/// release; the debug limit is loose on purpose (CI machines are shared); release allows 5 ms.
#[test]
fn ten_thousand_items_stay_fast() {
    let words = [
        "server", "deploy", "notes", "claude", "build", "logs", "api",
    ];
    let mut items = Vec::new();
    for i in 0..9_500 {
        let w = |n: usize| words[(i * 7 + n) % words.len()];
        let mut t = tab(&format!("t{i}"), w(0), w(1), &format!("/srv/{}/{i}", w(2)));
        t.agent = (i % 5 == 0).then(|| "claude".to_owned());
        items.push(Item::tab(&t));
    }
    for i in 0..500 {
        let body = "lorem ipsum dolor sit amet ".repeat(40);
        items.push(Item::note(&format!("n{i}"), &format!("note {i}"), &body));
    }
    let index = Index::new(items);
    assert_eq!(index.len(), 10_000);
    let start = Instant::now();
    let runs = 20;
    for q in ["s", "se", "dep", "clau lo", "xyz"]
        .iter()
        .cycle()
        .take(runs)
    {
        let _ = index.search(q, 20);
    }
    let per_key = start.elapsed() / u32::try_from(runs).unwrap_or(1);
    let limit = if cfg!(debug_assertions) { 40 } else { 5 };
    assert!(per_key.as_millis() < limit, "{per_key:?} per query");
}

#[test]
fn commands_and_settings_have_their_own_groups() {
    let index = Index::new(vec![
        Item::command("cmd:new", "Nova sessão", "New session"),
        Item::setting("set:theme", "Tema", "Theme color"),
        Item::session("s1", "nova-api", "home"),
    ]);
    let r = index.search("nova", 10);
    assert_eq!(ids(&r.commands), ["cmd:new"]);
    assert_eq!(ids(&r.tabs_and_sessions), ["s1"]);
    assert_eq!(ids(&index.search("theme", 10).settings), ["set:theme"]);
}

#[test]
fn a_command_is_found_without_accents_and_in_english() {
    let index = Index::new(vec![Item::command(
        "cmd:s",
        "Ir para sessão",
        "Go to session",
    )]);
    assert_eq!(ids(&index.search("sessao", 10).commands), ["cmd:s"]);
    assert_eq!(ids(&index.search("go to", 10).commands), ["cmd:s"]);
    let hit = &index.search("sessão", 10).commands[0];
    assert_eq!(spans(hit, FieldKind::Name), [(8, 15)]);
}

#[test]
fn keywords_do_not_match_by_subsequence() {
    let index = Index::new(vec![
        Item::command(
            "cmd:font",
            "Fonte no tamanho padrão",
            "Default font size text zoom",
        ),
        Item::setting("set:theme", "Tema", "Theme colors"),
    ]);
    let r = index.search("tema", 10);
    assert!(r.commands.is_empty());
    assert_eq!(ids(&r.settings), ["set:theme"]);
}

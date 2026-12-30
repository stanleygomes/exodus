//! O que a busca global faz além de achar abas e notas: os comandos e as
//! configurações que entram no índice (com o nome em inglês e sinônimos
//! como palavras-chave) e o estado de cada um para a linha (atalho, chave
//! ligada, valor atual).

use exodus_core::keymap::Action;
use exodus_core::search::Item;

use super::Root;
use super::search_list::{Flag, Pick, Sub};
use crate::i18n::{self, Locale, key};
use crate::settings::window::Page;
use crate::workspace::dock::App;

/// Um comando ou configuração do catálogo.
pub(super) struct Entry {
    /// ID no índice (`cmd:…` ou `set:…`).
    pub id: &'static str,
    /// Chave do nome no catálogo de textos.
    pub name: usize,
    /// Chave dos sinônimos (palavras soltas), se houver.
    pub words: Option<usize>,
    pub pick: Pick,
    /// Aparece na lista com a busca vazia.
    pub home: bool,
}

macro_rules! entry {
    ($id:literal, $name:expr, $words:expr, $pick:expr, $home:literal) => {
        Entry {
            id: $id,
            name: $name,
            words: $words,
            pick: $pick,
            home: $home,
        }
    };
}

/// Os comandos, na ordem da lista vazia (os de `home` primeiro).
pub(super) static COMMANDS: [Entry; 23] = [
    entry!(
        "cmd:go_session",
        key("search.cmd.go_session"),
        Some(key("search.words.go_session")),
        Pick::Open(Sub::Sessions(None)),
        true
    ),
    entry!(
        "cmd:switch_host",
        key("search.cmd.switch_host"),
        Some(key("search.words.switch_host")),
        Pick::Open(Sub::Hosts),
        true
    ),
    entry!(
        "cmd:new_session",
        key("search.cmd.new_session"),
        None,
        Pick::Action(Action::SessionNew),
        true
    ),
    entry!(
        "cmd:new_tab",
        key("search.cmd.new_tab"),
        None,
        Pick::Action(Action::TabNew),
        true
    ),
    entry!(
        "cmd:add_host",
        key("search.cmd.add_host"),
        Some(key("search.words.add_host")),
        Pick::AddHost,
        true
    ),
    entry!(
        "cmd:open_file",
        key("search.cmd.open_file"),
        Some(key("search.words.open_file")),
        Pick::Open(Sub::Files),
        true
    ),
    entry!(
        "cmd:open_port",
        key("search.cmd.open_port"),
        Some(key("search.words.open_port")),
        Pick::Open(Sub::Ports),
        true
    ),
    entry!(
        "cmd:reopen",
        key("search.cmd.reopen"),
        Some(key("search.words.reopen")),
        Pick::Action(Action::TabReopen),
        true
    ),
    entry!(
        "cmd:settings",
        key("search.cmd.settings"),
        Some(key("search.words.settings")),
        Pick::Action(Action::Settings),
        true
    ),
    entry!(
        "cmd:split_right",
        key("search.cmd.split_right"),
        None,
        Pick::Action(Action::PaneSplitRight),
        false
    ),
    entry!(
        "cmd:split_down",
        key("search.cmd.split_down"),
        None,
        Pick::Action(Action::PaneSplitDown),
        false
    ),
    entry!(
        "cmd:close_tab",
        key("search.cmd.close_tab"),
        None,
        Pick::Action(Action::TabClose),
        false
    ),
    entry!(
        "cmd:close_pane",
        key("search.cmd.close_pane"),
        None,
        Pick::Action(Action::PaneClose),
        false
    ),
    entry!(
        "cmd:zoom",
        key("search.cmd.zoom"),
        None,
        Pick::Action(Action::PaneZoom),
        false
    ),
    entry!(
        "cmd:sidebar",
        key("search.cmd.sidebar"),
        None,
        Pick::Action(Action::SidebarToggle),
        false
    ),
    entry!(
        "cmd:apps",
        key("search.cmd.apps"),
        None,
        Pick::Action(Action::PanelToggle),
        false
    ),
    entry!(
        "cmd:waiting",
        key("search.cmd.waiting"),
        Some(key("search.words.waiting")),
        Pick::Action(Action::AgentNextWaiting),
        false
    ),
    entry!(
        "cmd:font_bigger",
        key("search.cmd.font_bigger"),
        Some(key("search.words.font")),
        Pick::Action(Action::FontBigger),
        false
    ),
    entry!(
        "cmd:font_smaller",
        key("search.cmd.font_smaller"),
        Some(key("search.words.font")),
        Pick::Action(Action::FontSmaller),
        false
    ),
    entry!(
        "cmd:font_reset",
        key("search.cmd.font_reset"),
        Some(key("search.words.font")),
        Pick::Action(Action::FontReset),
        false
    ),
    entry!(
        "cmd:git",
        key("search.cmd.git"),
        None,
        Pick::App(App::Git),
        false
    ),
    entry!(
        "cmd:files",
        key("search.cmd.files"),
        None,
        Pick::App(App::Files),
        false
    ),
    entry!(
        "cmd:notes",
        key("search.cmd.notes"),
        None,
        Pick::App(App::Notes),
        false
    ),
];

/// As configurações: as que mudam daqui e as páginas das Configurações.
pub(super) static SETTINGS: [Entry; 20] = [
    entry!(
        "set:theme",
        key("search.set.theme"),
        Some(key("search.words.theme")),
        Pick::Open(Sub::Themes),
        false
    ),
    entry!(
        "set:mode",
        key("search.set.mode"),
        Some(key("search.words.mode")),
        Pick::Open(Sub::Mode),
        false
    ),
    entry!(
        "set:language",
        key("search.set.language"),
        Some(key("search.words.language")),
        Pick::Open(Sub::Language),
        false
    ),
    entry!(
        "set:font",
        key("search.set.font"),
        Some(key("search.words.font")),
        Pick::Open(Sub::Font),
        false
    ),
    entry!(
        "set:font_size",
        key("search.set.font_size"),
        Some(key("search.words.font")),
        Pick::Open(Sub::FontSize),
        false
    ),
    entry!(
        "set:cursor",
        key("search.set.cursor"),
        None,
        Pick::Open(Sub::Cursor),
        false
    ),
    entry!(
        "set:blink",
        key("search.set.blink"),
        None,
        Pick::Toggle(Flag::Blink),
        false
    ),
    entry!(
        "set:close_last",
        key("settings.tabs.on_close_last"),
        None,
        Pick::Open(Sub::CloseLast),
        false
    ),
    entry!(
        "set:inhibit",
        key("settings.power.inhibit"),
        Some(key("search.words.inhibit")),
        Pick::Open(Sub::Inhibit),
        false
    ),
    entry!(
        "set:lid",
        key("settings.power.lid"),
        None,
        Pick::Toggle(Flag::Lid),
        false
    ),
    entry!(
        "set:notify",
        key("settings.notifications.notify"),
        None,
        Pick::Toggle(Flag::Notify),
        false
    ),
    entry!(
        "set:sound",
        key("settings.notifications.sound"),
        None,
        Pick::Toggle(Flag::Sound),
        false
    ),
    entry!(
        "set:only_unfocused",
        key("settings.notifications.only_unfocused"),
        None,
        Pick::Toggle(Flag::OnlyUnfocused),
        false
    ),
    entry!(
        "set:updates",
        key("settings.notifications.updates"),
        None,
        Pick::Toggle(Flag::Updates),
        false
    ),
    entry!(
        "set:page_hosts",
        key("settings.page.hosts"),
        Some(key("search.words.page")),
        Pick::Page(Page::Hosts),
        false
    ),
    entry!(
        "set:page_appearance",
        key("settings.page.appearance"),
        Some(key("search.words.page")),
        Pick::Page(Page::Appearance),
        false
    ),
    entry!(
        "set:page_terminal",
        key("settings.page.terminal"),
        Some(key("search.words.page")),
        Pick::Page(Page::Terminal),
        false
    ),
    entry!(
        "set:page_shortcuts",
        key("settings.page.shortcuts"),
        Some(key("search.words.page")),
        Pick::Page(Page::Shortcuts),
        false
    ),
    entry!(
        "set:page_agent",
        key("settings.page.agent"),
        Some(key("search.words.page_agent")),
        Pick::Page(Page::Agent),
        false
    ),
    entry!(
        "set:page_about",
        key("settings.page.about"),
        Some(key("search.words.page")),
        Pick::Page(Page::About),
        false
    ),
];

/// O item do índice: o nome no idioma em uso; nas palavras, os sinônimos
/// e os dois em inglês.
pub(super) fn item(e: &Entry, setting: bool) -> Item {
    let name = i18n::text(e.name);
    let mut words = String::from(i18n::text_in(Locale::ENGLISH, e.name));
    if let Some(w) = e.words {
        for text in [i18n::text(w), i18n::text_in(Locale::ENGLISH, w)] {
            words.push(' ');
            words.push_str(text);
        }
    }
    if setting {
        Item::setting(e.id, name, &words)
    } else {
        Item::command(e.id, name, &words)
    }
}

impl Root {
    /// O atalho da ação, como as Configurações o mostram.
    pub(super) fn search_keys(&self, pick: &Pick) -> Option<String> {
        let Pick::Action(action) = pick else {
            return None;
        };
        self.keymap
            .keys_for(*action)
            .first()
            .map(crate::settings::shortcuts::pretty)
    }
}

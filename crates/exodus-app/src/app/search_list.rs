//! As linhas da busca global: com o campo vazio, os comandos da lista
//! principal; digitando, os grupos (abas e sessões, comandos,
//! configurações, notas); num subnível (`›`), as opções dele.

use exodus_core::keymap::Action;
use exodus_core::search::{Index, Item};
use exodus_proto::SessionId;
use gpui::App as Gpui;

use super::Root;
use super::search::Search;
use super::search_catalog::{self, Entry};
use super::search_subs::{
    close_label, cursor_label, font_label, inhibit_label, language_label, mode_label,
};
use crate::i18n;
use crate::settings::edit::Edit;
use crate::settings::window::Page;
use crate::workspace::dock::App;

/// Quantas linhas de cada grupo com o campo preenchido.
const LIMIT_TABS: usize = 6;
const LIMIT_COMMANDS: usize = 5;
const LIMIT_SETTINGS: usize = 5;
const LIMIT_NOTES: usize = 4;

/// O que a linha faz.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Pick {
    /// Aba ou sessão (o ID de `find::Target`).
    Hit(String),
    /// Nota (o ID dela).
    Note(String),
    /// Uma ação da casca.
    Action(Action),
    /// Abre um subnível.
    Open(Sub),
    /// Configurações › Hosts, já no adicionar.
    AddHost,
    /// Mostra um app da aba.
    App(App),
    /// Abre as Configurações nessa página.
    Page(Page),
    /// Liga ou desliga, sem fechar a busca.
    Toggle(Flag),
    /// Grava a escolha.
    Edit(Edit),
    /// Vai para a sessão.
    Session(String, SessionId),
    /// Abre a porta da sessão no navegador (host, sessão, porta).
    Port(String, SessionId, u16),
    /// Abre o arquivo no cartão.
    File(std::path::PathBuf),
}

/// Um subnível.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Sub {
    /// As sessões (de um host só, ou de todos).
    Sessions(Option<String>),
    Hosts,
    /// As portas dos terminais remotos (e uma digitada).
    Ports,
    /// Os arquivos do projeto do terminal focado.
    Files,
    Themes,
    Mode,
    Language,
    Font,
    FontSize,
    Cursor,
    CloseLast,
    Inhibit,
}

/// Uma configuração de liga/desliga.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Flag {
    Blink,
    Lid,
    Notify,
    Sound,
    OnlyUnfocused,
    Updates,
}

/// O que vai à direita da linha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mark {
    Plain,
    /// Abre um subnível.
    Chevron,
    /// A chave, ligada ou não.
    Toggle(bool),
    /// A opção em uso.
    Current,
}

/// Uma linha que se escolhe.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Row {
    pub pick: Pick,
    pub title: String,
    /// Texto apagado depois do título (valor atual, sessão, host).
    pub detail: Option<String>,
    /// O atalho, à direita.
    pub keys: Option<String>,
    pub mark: Mark,
}

/// Uma linha da lista: título de grupo ou linha que se escolhe.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Line {
    Title(&'static str),
    Row(Row),
}

impl Row {
    pub(super) fn new(pick: Pick, title: impl Into<String>) -> Self {
        let mark = match pick {
            Pick::Open(_) => Mark::Chevron,
            _ => Mark::Plain,
        };
        Self {
            pick,
            title: title.into(),
            detail: None,
            keys: None,
            mark,
        }
    }

    pub(super) fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub(super) fn current(mut self, on: bool) -> Self {
        if on {
            self.mark = Mark::Current;
        }
        self
    }
}

impl Root {
    /// As linhas para o estado da busca.
    pub(super) fn search_lines(&self, search: &Search, cx: &Gpui) -> Vec<Line> {
        if let Some(level) = &search.level {
            if level.sub == Sub::Files {
                let rows = self.file_rows(search.quick.as_ref(), &search.query);
                return rows.into_iter().map(Line::Row).collect();
            }
            let rows = self.sub_rows(&level.sub, search, cx);
            let mut rows = filter(rows, &search.query);
            if level.sub == Sub::Ports {
                self.typed_port(&search.query, &mut rows);
            }
            return rows.into_iter().map(Line::Row).collect();
        }
        if search.query.trim().is_empty() {
            return search_catalog::COMMANDS
                .iter()
                .filter(|e| e.home)
                .map(|e| Line::Row(self.entry_row(e, cx)))
                .collect();
        }
        self.found_lines(search, cx)
    }

    /// Os grupos do que a busca achou.
    fn found_lines(&self, search: &Search, cx: &Gpui) -> Vec<Line> {
        let r = search
            .index
            .search(&search.query, LIMIT_TABS.max(LIMIT_NOTES));
        let by_id = |id: &str| {
            search_catalog::COMMANDS
                .iter()
                .chain(&search_catalog::SETTINGS)
                .find(|e| e.id == id)
        };
        let best = |hits: &[exodus_core::search::Hit]| hits.first().map_or(0, |h| h.score);
        let mut groups: [(u32, &'static str, Vec<Row>); 4] = [
            (
                best(&r.tabs_and_sessions),
                t!("search.group_tabs"),
                r.tabs_and_sessions
                    .iter()
                    .take(LIMIT_TABS)
                    .map(|h| Row::new(Pick::Hit(h.id.clone()), String::new()))
                    .collect(),
            ),
            (
                best(&r.commands),
                t!("search.group_commands"),
                r.commands
                    .iter()
                    .take(LIMIT_COMMANDS)
                    .filter_map(|h| by_id(&h.id).map(|e| self.entry_row(e, cx)))
                    .collect(),
            ),
            (
                best(&r.settings),
                t!("search.group_settings"),
                r.settings
                    .iter()
                    .take(LIMIT_SETTINGS)
                    .filter_map(|h| by_id(&h.id).map(|e| self.entry_row(e, cx)))
                    .collect(),
            ),
            (
                best(&r.notes),
                t!("search.group_notes"),
                r.notes
                    .iter()
                    .take(LIMIT_NOTES)
                    .map(|h| Row::new(Pick::Note(h.id.clone()), String::new()))
                    .collect(),
            ),
        ];
        // O grupo com o melhor resultado vem primeiro (estável no empate).
        groups.sort_by_key(|g| std::cmp::Reverse(g.0));
        let mut out = Vec::new();
        for (_, title, rows) in groups.into_iter().filter(|(_, _, rows)| !rows.is_empty()) {
            out.push(Line::Title(title));
            out.extend(rows.into_iter().map(Line::Row));
        }
        out
    }

    /// A linha de um comando ou configuração, com o estado de agora.
    fn entry_row(&self, e: &Entry, cx: &Gpui) -> Row {
        let mut row = Row::new(e.pick.clone(), i18n::text(e.name));
        row.keys = self.search_keys(&e.pick);
        match &e.pick {
            Pick::Toggle(flag) => row.mark = Mark::Toggle(self.flag_on(*flag)),
            Pick::Open(sub) => row.detail = self.sub_value(sub, cx),
            Pick::Page(_) => row.detail = Some(t!("search.in_settings").to_owned()),
            _ => {}
        }
        row
    }

    /// A configuração de liga/desliga está ligada?
    pub(super) fn flag_on(&self, flag: Flag) -> bool {
        let c = &self.config;
        match flag {
            Flag::Blink => c.terminal.cursor_blink,
            Flag::Lid => c.power.inhibit_lid,
            Flag::Notify => c.notifications.enabled,
            Flag::Sound => c.notifications.sound,
            Flag::OnlyUnfocused => c.notifications.only_unfocused,
            Flag::Updates => c.notifications.updates,
        }
    }

    /// O valor em uso, ao lado do nome do subnível.
    fn sub_value(&self, sub: &Sub, cx: &Gpui) -> Option<String> {
        let c = &self.config;
        let text = match sub {
            Sub::Themes => self.live.read(cx).look().theme.name,
            Sub::Mode => mode_label(c.appearance.mode).to_owned(),
            Sub::Language => language_label(&c.appearance.language).to_owned(),
            Sub::Font => font_label(&c.terminal.font_family),
            Sub::FontSize => format!("{}", c.terminal.font_size),
            Sub::Cursor => cursor_label(c.terminal.cursor_style).to_owned(),
            Sub::CloseLast => close_label(c.tabs.close_last).to_owned(),
            Sub::Inhibit => inhibit_label(c.power.inhibit_suspend).to_owned(),
            Sub::Sessions(_) | Sub::Hosts | Sub::Ports | Sub::Files => return None,
        };
        Some(text)
    }
}

/// Filtra as opções do subnível pelo texto (o título e o detalhe).
fn filter(rows: Vec<Row>, query: &str) -> Vec<Row> {
    if query.trim().is_empty() {
        return rows;
    }
    let items = rows
        .iter()
        .enumerate()
        .map(|(i, r)| {
            Item::command(
                &i.to_string(),
                &r.title,
                r.detail.as_deref().unwrap_or_default(),
            )
        })
        .collect();
    let hits = Index::new(items).search(query, usize::MAX).commands;
    let mut rows: Vec<Option<Row>> = rows.into_iter().map(Some).collect();
    hits.iter()
        .filter_map(|h| h.id.parse::<usize>().ok())
        .filter_map(|i| rows.get_mut(i).and_then(Option::take))
        .collect()
}

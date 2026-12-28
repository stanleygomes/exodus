//! As opções de cada subnível da busca global (`›`): sessões, hosts,
//! temas (os do modo na tela primeiro), idioma, fonte, tamanho e as
//! escolhas do config, com a em uso marcada.

use exodus_core::config::{CloseLastTab, CursorStyle, InhibitSuspend, ThemeMode};
use gpui::App as Gpui;

use super::Root;
use super::search::Search;
use super::search_list::{Pick, Row, Sub};
use crate::i18n::{self, Locale};
use crate::settings::edit::Edit;

/// Tamanhos de fonte oferecidos no subnível.
const FONT_SIZES: std::ops::RangeInclusive<u8> = 9..=24;

impl Root {
    /// As opções do subnível, antes do filtro.
    pub(super) fn sub_rows(&self, sub: &Sub, search: &Search, cx: &Gpui) -> Vec<Row> {
        let c = &self.config;
        match sub {
            Sub::Sessions(host) => self.session_rows(host.as_deref()),
            Sub::Hosts => self.host_rows(),
            Sub::Ports => self.port_rows(),
            Sub::Files => Vec::new(),
            Sub::Themes => self.theme_rows(cx),
            Sub::Mode => choice_rows(c.appearance.mode, mode_label, Edit::Mode),
            Sub::Language => language_rows(&c.appearance.language),
            Sub::Font => font_rows(search.fonts.as_deref(), &c.terminal.font_family),
            Sub::FontSize => size_rows(c.terminal.font_size),
            Sub::Cursor => choice_rows(c.terminal.cursor_style, cursor_label, Edit::Cursor),
            Sub::CloseLast => choice_rows(c.tabs.close_last, close_label, Edit::CloseLast),
            Sub::Inhibit => choice_rows(c.power.inhibit_suspend, inhibit_label, Edit::Inhibit),
        }
    }

    fn session_rows(&self, only: Option<&str>) -> Vec<Row> {
        let active = self.active.as_ref().map(|k| (&k.host, &k.session));
        let many_hosts = self.ws.hosts.len() > 1;
        let mut rows = Vec::new();
        for h in self
            .ws
            .hosts
            .iter()
            .filter(|h| only.is_none_or(|o| o == h.id))
        {
            for s in &h.sessions {
                let pick = Pick::Session(h.id.clone(), s.id.clone());
                let mut row =
                    Row::new(pick, s.label.clone()).current(active == Some((&h.id, &s.id)));
                if many_hosts && only.is_none() {
                    row = row.detail(h.label.clone());
                }
                rows.push(row);
            }
        }
        rows
    }

    fn host_rows(&self) -> Vec<Row> {
        let active = self.active.as_ref().map(|k| &k.host);
        self.ws
            .hosts
            .iter()
            .map(|h| {
                let pick = Pick::Open(Sub::Sessions(Some(h.id.clone())));
                let count = tp!("search.sessions", h.sessions.len());
                let mut row = Row::new(pick, h.label.clone()).detail(count);
                if active == Some(&h.id) {
                    row.detail = row.detail.map(|d| format!("{d} · {}", t!("search.here")));
                }
                row
            })
            .collect()
    }

    /// Os temas: os do modo que está na tela primeiro.
    fn theme_rows(&self, cx: &Gpui) -> Vec<Row> {
        let live = self.live.read(cx);
        let in_use = self.config_look_name(cx);
        let showing_dark = live.look().theme.is_dark();
        let mut themes: Vec<_> = live.catalog().all().iter().collect();
        themes.sort_by_key(|t| t.is_dark() != showing_dark);
        themes
            .into_iter()
            .map(|t| {
                let dark = t.is_dark();
                let edit = if dark == showing_dark {
                    if dark {
                        Edit::DarkTheme(t.name.clone())
                    } else {
                        Edit::LightTheme(t.name.clone())
                    }
                } else {
                    Edit::ShowTheme(t.name.clone(), dark)
                };
                let side = if dark {
                    t!("settings.appearance.system_dark")
                } else {
                    t!("settings.appearance.system_light")
                };
                Row::new(Pick::Edit(edit), t.name.clone())
                    .detail(side)
                    .current(t.name == in_use)
            })
            .collect()
    }

    /// O tema gravado em uso (sem a prévia da seleção).
    fn config_look_name(&self, cx: &Gpui) -> String {
        let live = self.live.read(cx);
        crate::settings::look::Look::resolve(live.config(), live.system_dark(), live.catalog())
            .theme
            .name
    }
}

/// As opções de um `choice_enum` do config, com a em uso marcada.
fn choice_rows<T>(now: T, label: fn(T) -> &'static str, edit: fn(T) -> Edit) -> Vec<Row>
where
    T: exodus_core::config::Choice + Copy + PartialEq,
{
    T::ALL
        .iter()
        .map(|(v, _)| Row::new(Pick::Edit(edit(*v)), label(*v)).current(*v == now))
        .collect()
}

fn language_rows(now: &str) -> Vec<Row> {
    let mut rows = vec![
        Row::new(
            Pick::Edit(Edit::Language("auto".into())),
            t!("settings.appearance.language_auto"),
        )
        .current(now == "auto"),
    ];
    rows.extend(Locale::all().map(|l| {
        Row::new(Pick::Edit(Edit::Language(l.tag().into())), name_of(l)).current(now == l.tag())
    }));
    rows
}

fn font_rows(fonts: Option<&[String]>, now: &str) -> Vec<Row> {
    let auto = Row::new(
        Pick::Edit(Edit::FontFamily(AUTO_FONT.into())),
        font_label(AUTO_FONT),
    )
    .current(now == AUTO_FONT);
    let mut rows = vec![auto];
    rows.extend(
        fonts.unwrap_or_default().iter().map(|f| {
            Row::new(Pick::Edit(Edit::FontFamily(f.clone())), f.clone()).current(f == now)
        }),
    );
    rows
}

fn size_rows(now: f64) -> Vec<Row> {
    let mut sizes: Vec<f64> = FONT_SIZES.map(f64::from).collect();
    if !sizes.iter().any(|s| (s - now).abs() < f64::EPSILON) {
        sizes.push(now);
        sizes.sort_by(f64::total_cmp);
    }
    sizes
        .into_iter()
        .map(|s| {
            Row::new(Pick::Edit(Edit::SetFontSize(s)), format!("{s}"))
                .current((s - now).abs() < f64::EPSILON)
        })
        .collect()
}

/// A família `monospace`: a primeira mono boa instalada.
pub(super) const AUTO_FONT: &str = "monospace"; // no-i18n: valor do config

pub(super) fn font_label(family: &str) -> String {
    if family == AUTO_FONT {
        t!("settings.terminal.auto_font").to_owned()
    } else {
        family.to_owned()
    }
}

fn name_of(l: Locale) -> &'static str {
    i18n::text_in(l, const { i18n::key("meta.language_name") })
}

pub(super) fn language_label(tag: &str) -> &'static str {
    Locale::from_tag(tag).map_or(t!("settings.appearance.language_auto"), name_of)
}

pub(super) fn mode_label(m: ThemeMode) -> &'static str {
    match m {
        ThemeMode::Auto => t!("settings.appearance.mode_auto"),
        ThemeMode::Light => t!("settings.appearance.mode_light"),
        ThemeMode::Dark => t!("settings.appearance.mode_dark"),
    }
}

pub(super) fn cursor_label(c: CursorStyle) -> &'static str {
    match c {
        CursorStyle::Block => t!("search.cursor.block"),
        CursorStyle::Bar => t!("search.cursor.bar"),
        CursorStyle::Underline => t!("search.cursor.underline"),
    }
}

pub(super) fn close_label(c: CloseLastTab) -> &'static str {
    match c {
        CloseLastTab::CloseSession => t!("settings.tabs.close_session"),
        CloseLastTab::KeepSession => t!("settings.tabs.keep_session"),
    }
}

pub(super) fn inhibit_label(i: InhibitSuspend) -> &'static str {
    match i {
        InhibitSuspend::Never => t!("settings.power.never"),
        InhibitSuspend::AgentWorking => t!("settings.power.agent_working"),
        InhibitSuspend::Always => t!("settings.power.always"),
    }
}

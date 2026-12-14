//! A data das notas no fuso local (`jiff`), como no Apple Notes: a seção
//! da lista (Hoje, Ontem, Últimos 7 dias, Últimos 30 dias, o mês, o ano),
//! a hora curta de cada linha e a data longa no topo da nota. Sem GPUI.

use std::time::SystemTime;

use jiff::Timestamp;
use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;

/// A seção da lista onde a nota cai.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    /// Mudou hoje.
    Today,
    /// Ontem.
    Yesterday,
    /// De 2 a 7 dias atrás.
    Week,
    /// De 8 a 30 dias atrás.
    Month,
    /// Antes disso, neste ano: o mês (1 = janeiro).
    InMonth(i8),
    /// Em outro ano.
    Year(i16),
}

impl Section {
    /// O título da seção.
    #[must_use]
    pub fn label(self) -> String {
        match self {
            Self::Today => t!("notes.today").to_owned(),
            Self::Yesterday => t!("notes.yesterday").to_owned(),
            Self::Week => t!("notes.last_7").to_owned(),
            Self::Month => t!("notes.last_30").to_owned(),
            Self::InMonth(m) => capitalize(month_name(m)),
            Self::Year(y) => y.to_string(),
        }
    }
}

/// `t` no fuso local (sem fuso conhecido, UTC).
#[must_use]
pub fn local(t: SystemTime) -> DateTime {
    let ts = Timestamp::try_from(t).unwrap_or(Timestamp::UNIX_EPOCH);
    ts.to_zoned(TimeZone::system()).datetime()
}

/// A seção de uma nota que mudou em `when`, vista em `now`.
#[must_use]
pub fn section(when: DateTime, now: DateTime) -> Section {
    match days_between(when.date(), now.date()) {
        ..=0 => Section::Today,
        1 => Section::Yesterday,
        2..=7 => Section::Week,
        8..=30 => Section::Month,
        _ if when.year() == now.year() => Section::InMonth(when.month()),
        _ => Section::Year(when.year()),
    }
}

/// A data na linha da lista: a hora (hoje), "Ontem", o dia da semana
/// (nesta semana) ou a data curta.
#[must_use]
pub fn short(when: DateTime, now: DateTime) -> String {
    match days_between(when.date(), now.date()) {
        ..=0 => time(when),
        1 => t!("notes.yesterday").to_owned(),
        2..=6 => capitalize(weekday_name(when.date())),
        _ => t!(
            "date.short",
            day = format!("{:02}", when.day()),
            month = format!("{:02}", when.month()),
            year = when.year()
        ),
    }
}

/// A data longa do topo da nota ("14 de dezembro de 2026 às 08:02").
#[must_use]
pub fn long(when: DateTime) -> String {
    t!(
        "date.long",
        day = when.day(),
        month = month_name(when.month()),
        year = when.year(),
        time = time(when)
    )
}

fn time(when: DateTime) -> String {
    format!("{:02}:{:02}", when.hour(), when.minute())
}

/// Dias de `a` até `b` (negativo se `a` é depois).
fn days_between(a: Date, b: Date) -> i64 {
    a.until(b).map_or(0, |s| i64::from(s.get_days()))
}

fn month_name(m: i8) -> &'static str {
    match m {
        1 => t!("date.month_1"),
        2 => t!("date.month_2"),
        3 => t!("date.month_3"),
        4 => t!("date.month_4"),
        5 => t!("date.month_5"),
        6 => t!("date.month_6"),
        7 => t!("date.month_7"),
        8 => t!("date.month_8"),
        9 => t!("date.month_9"),
        10 => t!("date.month_10"),
        11 => t!("date.month_11"),
        _ => t!("date.month_12"),
    }
}

fn weekday_name(d: Date) -> &'static str {
    match d.weekday().to_monday_one_offset() {
        1 => t!("date.weekday_1"),
        2 => t!("date.weekday_2"),
        3 => t!("date.weekday_3"),
        4 => t!("date.weekday_4"),
        5 => t!("date.weekday_5"),
        6 => t!("date.weekday_6"),
        _ => t!("date.weekday_7"),
    }
}

/// Primeira letra maiúscula ("dezembro" → "Dezembro").
fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    chars.next().map_or_else(String::new, |c| {
        c.to_uppercase().chain(chars).collect::<String>()
    })
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    fn at(y: i16, m: i8, d: i8) -> DateTime {
        date(y, m, d).at(8, 2, 0, 0)
    }

    #[test]
    fn secoes_como_no_apple_notes() {
        let now = at(2026, 12, 14);
        assert_eq!(section(at(2026, 12, 14), now), Section::Today);
        assert_eq!(section(at(2026, 12, 15), now), Section::Today, "futuro");
        assert_eq!(section(at(2026, 12, 13), now), Section::Yesterday);
        assert_eq!(section(at(2026, 12, 7), now), Section::Week);
        assert_eq!(section(at(2026, 11, 20), now), Section::Month);
        assert_eq!(section(at(2026, 3, 1), now), Section::InMonth(3));
        assert_eq!(section(at(2025, 12, 31), now), Section::Year(2025));
        assert_eq!(Section::InMonth(3).label(), "Março");
        assert_eq!(Section::Week.label(), "Últimos 7 dias");
    }

    #[test]
    fn data_curta_e_longa() {
        let now = at(2026, 12, 14);
        assert_eq!(short(at(2026, 12, 14), now), "08:02");
        assert_eq!(short(at(2026, 12, 13), now), "Ontem");
        assert_eq!(short(at(2026, 12, 10), now), "Quinta");
        assert_eq!(short(at(2026, 11, 2), now), "02/11/2026");
        assert_eq!(long(at(2026, 4, 1)), "1 de abril de 2026 às 08:02");
    }
}

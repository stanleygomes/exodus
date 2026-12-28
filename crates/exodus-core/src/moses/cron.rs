//! Quando uma rotina roda: cron de 5 campos (minuto, hora, dia do mês, mês,
//! dia da semana) ou uma vez numa data. O disparo é do `systemd --user`,
//! então tudo vira o `OnCalendar=` dele ([`When::on_calendar`]).

use super::MosesError;

/// Quando a rotina roda.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum When {
    /// Sempre que o cron casar.
    Cron(Cron),
    /// Uma vez, nesta data e hora local (`2026-12-29 09:00`).
    Once(String),
}

impl When {
    /// O `OnCalendar=` do timer.
    #[must_use]
    pub fn on_calendar(&self) -> String {
        match self {
            Self::Cron(c) => c.on_calendar(),
            Self::Once(at) => format!("{at}:00"),
        }
    }

    /// O texto como foi escrito.
    #[must_use]
    pub fn text(&self) -> &str {
        match self {
            Self::Cron(c) => &c.text,
            Self::Once(at) => at,
        }
    }

    /// Lê uma data `AAAA-MM-DD HH:MM`.
    ///
    /// # Errors
    /// Quando o texto não é uma data nesse formato.
    pub fn once(text: &str) -> Result<Self, MosesError> {
        let bad = || MosesError::BadDate(text.to_owned());
        let (date, time) = text.trim().split_once(' ').ok_or_else(bad)?;
        let parts: Vec<&str> = date.split('-').collect();
        let [y, m, d] = parts.as_slice() else {
            return Err(bad());
        };
        let (h, min) = time.split_once(':').ok_or_else(bad)?;
        let num = |s: &str, len: usize, lo: u32, hi: u32| {
            (s.len() == len && s.bytes().all(|b| b.is_ascii_digit()))
                .then(|| s.parse::<u32>().ok())
                .flatten()
                .filter(|n| (lo..=hi).contains(n))
        };
        let ok = num(y, 4, 2000, 9999).is_some()
            && num(m, 2, 1, 12).is_some()
            && num(d, 2, 1, 31).is_some()
            && num(h, 2, 0, 23).is_some()
            && num(min, 2, 0, 59).is_some();
        if ok {
            Ok(Self::Once(format!("{y}-{m}-{d} {h}:{min}")))
        } else {
            Err(bad())
        }
    }
}

/// Um cron de 5 campos já validado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cron {
    text: String,
    minute: Vec<u8>,
    hour: Vec<u8>,
    day: Vec<u8>,
    month: Vec<u8>,
    weekday: Vec<u8>,
}

/// Faixa de cada campo, na ordem.
const FIELDS: [(u8, u8); 5] = [(0, 59), (0, 23), (1, 31), (1, 12), (0, 7)];
/// Nomes do systemd para os dias (0 e 7 = domingo).
const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

impl Cron {
    /// Lê `"0 9 * * 1-5"`.
    ///
    /// # Errors
    /// Campo a mais ou a menos, número fora da faixa, ou dia do mês e da
    /// semana juntos (o cron junta os dois com "ou"; o systemd com "e").
    pub fn parse(text: &str) -> Result<Self, MosesError> {
        let bad = || MosesError::BadCron(text.to_owned());
        let fields: Vec<&str> = text.split_whitespace().collect();
        if fields.len() != 5 {
            return Err(bad());
        }
        let mut sets = Vec::with_capacity(5);
        for (field, (lo, hi)) in fields.iter().zip(FIELDS) {
            sets.push(field_set(field, lo, hi).ok_or_else(bad)?);
        }
        let mut weekday: Vec<u8> = sets[4].iter().map(|d| d % 7).collect();
        weekday.sort_unstable();
        weekday.dedup();
        let any_day = fields[2] == "*";
        let any_weekday = fields[4] == "*";
        if !any_day && !any_weekday {
            return Err(MosesError::DayAndWeekday(text.to_owned()));
        }
        Ok(Self {
            text: fields.join(" "),
            minute: sets[0].clone(),
            hour: sets[1].clone(),
            day: if any_day { Vec::new() } else { sets[2].clone() },
            month: if fields[3] == "*" {
                Vec::new()
            } else {
                sets[3].clone()
            },
            weekday: if any_weekday { Vec::new() } else { weekday },
        })
    }

    /// O texto como foi escrito (normalizado nos espaços).
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// O `OnCalendar=` equivalente (`Mon..Fri *-*-* 09:00:00`).
    #[must_use]
    pub fn on_calendar(&self) -> String {
        let list = |v: &[u8], full: usize| {
            if v.is_empty() || v.len() == full {
                "*".to_owned()
            } else {
                v.iter()
                    .map(|n| format!("{n:02}"))
                    .collect::<Vec<_>>()
                    .join(",")
            }
        };
        let days = if self.weekday.is_empty() || self.weekday.len() == 7 {
            String::new()
        } else {
            let names: Vec<&str> = self.weekday.iter().map(|d| DAYS[usize::from(*d)]).collect();
            format!("{} ", names.join(","))
        };
        format!(
            "{days}*-{}-{} {}:{}:00",
            list(&self.month, 12),
            list(&self.day, 31),
            list(&self.hour, 24),
            list(&self.minute, 60),
        )
    }
}

/// Os valores de um campo (`*`, `5`, `1-5`, `*/10`, `1-30/5`, listas).
fn field_set(field: &str, lo: u8, hi: u8) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    for part in field.split(',') {
        let (range, step) = match part.split_once('/') {
            Some((r, s)) => (r, s.parse::<u8>().ok().filter(|s| *s > 0)?),
            None => (part, 1),
        };
        let (a, b) = match range {
            "*" => (lo, hi),
            r => match r.split_once('-') {
                Some((a, b)) => (value(a)?, value(b)?),
                None if step > 1 => (value(r)?, hi),
                None => (value(r)?, value(r)?),
            },
        };
        if a < lo || b > hi || a > b {
            return None;
        }
        out.extend((a..=b).step_by(usize::from(step)));
    }
    out.sort_unstable();
    out.dedup();
    (!out.is_empty()).then_some(out)
}

fn value(text: &str) -> Option<u8> {
    if let Some(i) = DAYS
        .iter()
        .position(|d| d.eq_ignore_ascii_case(text))
        .and_then(|i| u8::try_from(i).ok())
    {
        return Some(i);
    }
    text.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cal(text: &str) -> String {
        Cron::parse(text).unwrap().on_calendar()
    }

    #[test]
    fn cron_vira_on_calendar() {
        assert_eq!(cal("0 9 * * 1-5"), "Mon,Tue,Wed,Thu,Fri *-*-* 09:00:00");
        assert_eq!(cal("*/15 * * * *"), "*-*-* *:00,15,30,45:00");
        assert_eq!(cal("30 8,18 1 * *"), "*-*-01 08,18:30:00");
        assert_eq!(cal("0 0 * 6 0"), "Sun *-06-* 00:00:00");
        assert_eq!(cal("5 7 * * 7"), "Sun *-*-* 07:05:00");
        assert_eq!(cal("0 10 * * mon,fri"), "Mon,Fri *-*-* 10:00:00");
        assert_eq!(cal("0 10 * * 0-7"), "*-*-* 10:00:00");
    }

    #[test]
    fn cron_invalido_e_recusado() {
        for bad in [
            "",
            "0 9 * *",
            "60 * * * *",
            "0 24 * * *",
            "* * 0 * *",
            "*/0 * * * *",
            "5-1 * * * *",
            "x * * * *",
        ] {
            assert!(Cron::parse(bad).is_err(), "{bad}");
        }
        assert!(matches!(
            Cron::parse("0 9 1 * 1"),
            Err(MosesError::DayAndWeekday(_))
        ));
    }

    #[test]
    fn uma_vez_numa_data() {
        let w = When::once("2026-12-29 09:00").unwrap();
        assert_eq!(w.on_calendar(), "2026-12-29 09:00:00");
        for bad in [
            "2026-12-29",
            "2026-13-01 09:00",
            "26-12-29 09:00",
            "2026-12-29 9:00",
        ] {
            assert!(When::once(bad).is_err(), "{bad}");
        }
    }
}

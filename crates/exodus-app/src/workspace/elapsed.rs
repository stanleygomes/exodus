//! Textos de tempo da linha da aba: "45 s", "12 min", "1 h 05", "há 4 min".

use exodus_core::agents::{Phase, Run};

use super::{AgentState, Tab};

/// Duração curta: "45 s", "12 min", "1 h 05".
#[must_use]
pub fn short(ms: i64) -> String {
    let s = ms.max(0) / 1000;
    match s {
        0..60 => format!("{s} s"),
        60..3600 => format!("{} min", s / 60),
        _ => format!("{} h {:02}", s / 3600, (s % 3600) / 60),
    }
}

/// Há quanto tempo: "agora", "há 4 min", "há 1 h 05".
#[must_use]
pub fn ago(ms: i64) -> String {
    if ms < 60_000 {
        "agora".to_owned()
    } else {
        format!("há {}", short(ms))
    }
}

/// Estado atual para o hover da aba: "trabalhando há 12 min",
/// "esperando há 4 min", "terminou há 3 min · durou 8 min".
#[must_use]
pub fn status_line(tab: &Tab, now_ms: i64) -> Option<String> {
    let info = &tab.agent_info;
    let since = |t: Option<i64>| t.map(|t| now_ms - t);
    let lasted = info
        .duration_ms
        .map(|d| format!(" · durou {}", short(d)))
        .unwrap_or_default();
    match tab.agent? {
        AgentState::Working => Some(format!("trabalhando há {}", short(since(info.started_ms)?))),
        AgentState::Blocked => Some(format!("esperando {}", ago(since(info.since_ms)?))),
        AgentState::Done => Some(format!("terminou {}{lasted}", ago(since(info.since_ms)?))),
        AgentState::Error => Some(format!("deu erro {}{lasted}", ago(since(info.since_ms)?))),
    }
}

/// Uma execução do histórico: "claude · terminou · 8 min · há 2 h".
#[must_use]
pub fn run_line(run: &Run, now_ms: i64) -> String {
    let state = match run.state {
        Phase::Done => "terminou",
        Phase::Error => "erro",
        Phase::Blocked => "esperando",
        Phase::Working => "trabalhando",
        Phase::Idle => "parou",
    };
    let mut parts = vec![
        run.app.clone().unwrap_or_else(|| "agente".into()),
        state.into(),
    ];
    parts.extend(run.duration_ms().map(short));
    parts.extend(run.ended_ms.map(|e| ago(now_ms - e)));
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn textos() {
        assert_eq!(short(-5), "0 s");
        assert_eq!(short(45_900), "45 s");
        assert_eq!(short(12 * 60_000 + 59_000), "12 min");
        assert_eq!(short(65 * 60_000), "1 h 05");
        assert_eq!(ago(30_000), "agora");
        assert_eq!(ago(4 * 60_000), "há 4 min");
    }

    #[test]
    fn linha_de_execucao() {
        let run = Run {
            key: exodus_core::agents::TabKey::new("h", "s", "t"),
            app: Some("claude".into()),
            started_ms: 0,
            ended_ms: Some(8 * 60_000),
            state: Phase::Done,
            msg: None,
            cwd: None,
        };
        assert_eq!(
            run_line(&run, 3 * 3_600_000),
            "claude · terminou · 8 min · há 2 h 52"
        );
    }
}

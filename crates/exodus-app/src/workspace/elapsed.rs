//! Textos de tempo da linha da aba: "45 s", "12 min", "1 h 05", "há 4 min".

use exodus_core::agents::{Phase, Run};

use super::{AgentState, Tab};

/// Duração curta: "45 s", "12 min", "1 h 05".
#[must_use]
pub fn short(ms: i64) -> String {
    let s = ms.max(0) / 1000;
    match s {
        0..60 => tp!("time.seconds", s),
        60..3600 => tp!("time.minutes", s / 60),
        _ => t!(
            "time.hours",
            h = s / 3600,
            m = format!("{:02}", (s % 3600) / 60)
        ),
    }
}

/// Há quanto tempo: t!("time.now"), "há 4 min", "há 1 h 05".
#[must_use]
pub fn ago(ms: i64) -> String {
    if ms < 60_000 {
        t!("time.now").to_owned()
    } else {
        t!("time.ago", time = short(ms))
    }
}

/// Estado atual para o hover da aba: "trabalhando há 12 min",
/// "esperando há 4 min", "terminou há 3 min · durou 8 min".
#[must_use]
pub fn status_line(tab: &Tab, now_ms: i64) -> Option<String> {
    let info = &tab.agent_info;
    let since = |t: Option<i64>| t.map(|t| now_ms - t);
    let with_lasted = |line: String| match info.duration_ms {
        Some(d) => format!("{line} · {}", t!("agent.status.lasted", time = short(d))),
        None => line,
    };
    let line = match tab.agent? {
        AgentState::Working => t!(
            "agent.status.working",
            time = short(since(info.started_ms)?)
        ),
        AgentState::Blocked => {
            let ms = since(info.since_ms)?;
            if ms < 60_000 {
                t!("agent.status.blocked_now").to_owned()
            } else {
                t!("agent.status.blocked", time = short(ms))
            }
        }
        AgentState::Done => with_lasted(since_text(
            since(info.since_ms)?,
            t!("agent.status.done_now"),
            |time| t!("agent.status.done", time = time),
        )),
        AgentState::Error => with_lasted(since_text(
            since(info.since_ms)?,
            t!("agent.status.error_now"),
            |time| t!("agent.status.error", time = time),
        )),
    };
    Some(line)
}

/// `now` abaixo de um minuto; senão `ago` com a duração curta.
fn since_text(ms: i64, now: &str, ago: impl Fn(String) -> String) -> String {
    if ms < 60_000 {
        now.to_owned()
    } else {
        ago(short(ms))
    }
}

/// Uma execução do histórico: "claude · terminou · 8 min · há 2 h".
#[must_use]
pub fn run_line(run: &Run, now_ms: i64) -> String {
    let state = match run.state {
        Phase::Done => t!("agent.phase.done"),
        Phase::Error => t!("agent.phase.error"),
        Phase::Blocked => t!("agent.phase.blocked"),
        Phase::Working => t!("agent.phase.working"),
        Phase::Idle => t!("agent.phase.idle"),
    };
    let mut parts = vec![
        run.app
            .clone()
            .unwrap_or_else(|| t!("agent.generic").into()),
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
        assert_eq!(ago(30_000), t!("time.now"));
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

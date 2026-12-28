//! `exodus moses routine …`: as rotinas do Moses sem janela
//! (`exodus_cli::moses`). Quem mais usa é o próprio agente.

use exodus_cli::moses::{Context, MosesCmd};
use exodus_core::moses::MosesError;
use exodus_core::moses::Routine;
use exodus_core::moses::cron::When;
use exodus_core::moses::runs::{Run, Runs};
use exodus_core::moses::systemd::{UserSystemctl, next_runs};
use serde_json::{Value, json};

use super::run::{Done, Fail, pretty};

impl From<MosesError> for Fail {
    fn from(e: MosesError) -> Self {
        let msg = match e {
            MosesError::NotConfigured => t!("cli.moses.not_configured").to_owned(),
            MosesError::NoRoutine(id) => t!("cli.moses.not_found", id = id),
            MosesError::NoSystemd => t!("cli.moses.no_systemd").to_owned(),
            other => t!("cli.moses.failed", error = other),
        };
        Self(1, msg)
    }
}

/// Roda o pedido.
pub(super) fn run(cmd: &MosesCmd, json: bool) -> Done {
    let cx = Context::load()?;
    match cmd {
        MosesCmd::List => list(&cx, json),
        MosesCmd::Show(id) => {
            let r = cx.get(id)?;
            Ok(if json {
                pretty(&routine_json(&cx, &r, None))
            } else {
                format!("{}\n\n{}", line(&r), r.prompt)
            })
        }
        MosesCmd::Add { name, when, prompt } => {
            let r = cx.add(name, when, prompt)?;
            Ok(done(&cx, &r, json))
        }
        MosesCmd::Edit { .. } => {
            let r = cx.edit(cmd)?;
            Ok(done(&cx, &r, json))
        }
        MosesCmd::Remove(id) => {
            cx.remove(id)?;
            Ok(String::new())
        }
        MosesCmd::Run { id, scheduled } => {
            let run = cx.run(id, *scheduled)?;
            let runs = cx.runs(id)?;
            Ok(if json {
                pretty(&run_json(&runs, &run))
            } else {
                runs.log(&run).display().to_string()
            })
        }
        MosesCmd::Runs(id) => {
            let runs = cx.runs(id)?;
            let all: Vec<Value> = runs.list().iter().map(|r| run_json(&runs, r)).collect();
            Ok(pretty(&Value::Array(all)))
        }
        MosesCmd::Sync => {
            cx.sync()?;
            Ok(String::new())
        }
    }
}

fn done(cx: &Context, r: &Routine, json: bool) -> String {
    if json {
        pretty(&routine_json(cx, r, None))
    } else {
        r.id.clone()
    }
}

fn list(cx: &Context, json: bool) -> Done {
    let listing = cx.store.list();
    if json {
        let next = next_runs(&UserSystemctl);
        let all: Vec<Value> = listing
            .routines
            .iter()
            .map(|r| routine_json(cx, r, next.get(&r.id).copied()))
            .collect();
        return Ok(pretty(&Value::Array(all)));
    }
    let mut lines: Vec<String> = listing.routines.iter().map(line).collect();
    for (id, e) in &listing.broken {
        lines.push(t!("cli.moses.broken", id = id, error = e));
    }
    if lines.is_empty() {
        return Ok(t!("cli.moses.none").to_owned());
    }
    Ok(lines.join("\n"))
}

fn line(r: &Routine) -> String {
    let state = if r.enabled {
        t!("cli.moses.on")
    } else {
        t!("cli.moses.off")
    };
    format!("{}  {}  [{}]  {state}", r.id, r.name, r.when.text())
}

fn routine_json(cx: &Context, r: &Routine, next: Option<u64>) -> Value {
    let (kind, when) = match &r.when {
        When::Cron(c) => ("cron", c.text().to_owned()),
        When::Once(at) => ("at", at.clone()),
    };
    let runs = Runs::of(&cx.home, &r.id);
    json!({
        "id": r.id,
        "name": r.name,
        kind: when,
        "prompt": r.prompt,
        "enabled": r.enabled,
        "next": next,
        "last": runs.last().map(|l| run_json(&runs, &l)),
    })
}

fn run_json(runs: &Runs, run: &Run) -> Value {
    json!({
        "started": run.started,
        "finished": run.finished,
        "code": run.code,
        "log": runs.log(run).display().to_string(),
    })
}

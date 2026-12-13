//! From the raw list to the plan: classify each binding, cancel removals
//! of bindings added earlier in the same file, detect keys bound to
//! several actions, then compare with the effective keymap.

use serde_json::Value;

use super::commands::{action_of, fits};
use super::keys::convert;
use super::when::{Context, context};
use super::{Entry, ImportPlan, SkipReason, Skipped, takes_terminal_key};
use crate::keymap::{Action, Key, Keymap};

/// A binding that passed the per-entry checks.
#[derive(Clone)]
struct Candidate {
    key: Key,
    action: Action,
    command: String,
    context: Context,
    removal: bool,
    written: String,
}

pub(super) fn resolve(items: &[Value], keymap: &Keymap) -> ImportPlan {
    let mut plan = ImportPlan::default();
    let (mut adds, mut removals) = (Vec::<Candidate>::new(), Vec::<Candidate>::new());
    for item in items {
        match classify(item) {
            Err(skipped) => plan.skipped.push(skipped),
            Ok(c) if c.removal => {
                let earlier = adds.iter().position(|a| {
                    a.key == c.key && c.command.strip_prefix('-') == Some(a.command.as_str())
                });
                match earlier {
                    Some(i) => drop(adds.remove(i)),
                    None => removals.push(c),
                }
            }
            Ok(c) => adds.push(c),
        }
    }
    let mut entries = unique_adds(adds, &mut plan.skipped);
    entries.extend(paired_removals(
        removals,
        &entries,
        keymap,
        &mut plan.skipped,
    ));
    for entry in entries {
        place(entry, keymap, &mut plan);
    }
    plan
}

fn classify(item: &Value) -> Result<Candidate, Skipped> {
    let text = |name: &str| item.get(name).and_then(Value::as_str).map(str::to_owned);
    let (Some(written), Some(command)) = (text("key"), text("command")) else {
        return Err(Skipped {
            key: text("key").unwrap_or_default(),
            command: text("command").unwrap_or_default(),
            reason: SkipReason::Malformed,
        });
    };
    let skip = |reason| Skipped {
        key: written.clone(),
        command: command.clone(),
        reason,
    };
    let removal = command.starts_with('-');
    let key = convert(&written).map_err(skip)?;
    let ctx = context(item.get("when").and_then(Value::as_str)).map_err(skip)?;
    if item.get("args").is_some() && !removal {
        return Err(skip(SkipReason::HasArgs));
    }
    let Some(action) = action_of(command.trim_start_matches('-')) else {
        let reason = if removal {
            SkipReason::RemovalWithoutPair
        } else {
            SkipReason::UnknownCommand
        };
        return Err(skip(reason));
    };
    if !fits(action, ctx) {
        return Err(skip(SkipReason::WrongContext(ctx)));
    }
    Ok(Candidate {
        key,
        action,
        command,
        context: ctx,
        removal,
        written,
    })
}

/// One entry per key; a key bound to several Exodus actions is skipped.
fn unique_adds(adds: Vec<Candidate>, skipped: &mut Vec<Skipped>) -> Vec<Candidate> {
    let mut out: Vec<Candidate> = Vec::new();
    for (i, c) in adds.iter().enumerate() {
        let same_key: Vec<&Candidate> = adds.iter().filter(|a| a.key == c.key).collect();
        let mut actions: Vec<Action> = Vec::new();
        for a in &same_key {
            if !actions.contains(&a.action) {
                actions.push(a.action);
            }
        }
        if actions.len() > 1 {
            skipped.push(Skipped {
                key: c.written.clone(),
                command: c.command.clone(),
                reason: SkipReason::SameKey(actions),
            });
        } else if !adds[..i].iter().any(|a| a.key == c.key) {
            out.push(c.clone());
        }
    }
    out
}

/// Removals become `none` when the key does that action now in Exodus.
fn paired_removals(
    removals: Vec<Candidate>,
    adds: &[Candidate],
    keymap: &Keymap,
    skipped: &mut Vec<Skipped>,
) -> Vec<Candidate> {
    let mut out: Vec<Candidate> = Vec::new();
    for mut c in removals {
        if adds.iter().chain(&out).any(|a| a.key == c.key) {
            continue;
        }
        if keymap.lookup(&c.key) == Some(c.action) {
            c.action = Action::None;
            out.push(c);
        } else {
            skipped.push(Skipped {
                key: c.written,
                command: c.command,
                reason: SkipReason::RemovalWithoutPair,
            });
        }
    }
    out
}

fn place(c: Candidate, keymap: &Keymap, plan: &mut ImportPlan) {
    let current = keymap.lookup(&c.key);
    if current == Some(c.action) {
        plan.skipped.push(Skipped {
            key: c.written,
            command: c.command,
            reason: SkipReason::AlreadyBound,
        });
        return;
    }
    let entry = Entry {
        guarded: takes_terminal_key(&c.key, c.action),
        key: c.key,
        action: c.action,
        command: c.command,
        context: c.context,
        current,
    };
    if current.is_some() && entry.action != Action::None {
        plan.conflicts.push(entry);
    } else {
        plan.ready.push(entry);
    }
}

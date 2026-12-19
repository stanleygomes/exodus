//! `exodus notes`: as notas sem janela (`exodus_cli::notes`).

use exodus_cli::notes::{self, NotesCmd};
use exodus_core::notes::NoteError;
use serde_json::{Value, json};

use super::run::{Done, Fail, pretty, read};
use crate::git_panel::history::{now, relative};

impl From<NoteError> for Fail {
    fn from(e: NoteError) -> Self {
        let msg = match e {
            NoteError::NotFound(id) => t!("cli.notes.not_found", id = id),
            NoteError::InvalidName(name) => t!("cli.notes.bad_name", name = name),
            other => t!("cli.io", error = other),
        };
        Self(1, msg)
    }
}

/// Roda o pedido de notas.
pub(super) fn run(cmd: &NotesCmd, json: bool) -> Done {
    let store = notes::store()?;
    match cmd {
        NotesCmd::List => list(store.list()?, json),
        NotesCmd::Search(q) => list(store.search(q)?, json),
        NotesCmd::Show(id) => {
            let text = store.read(id)?;
            Ok(if json {
                pretty(&json!({ "id": id, "text": text }))
            } else {
                text
            })
        }
        NotesCmd::New { title, body } => {
            let body = body.as_ref().map(read).transpose()?.map(|(text, _)| text);
            let id = notes::create(&store, title, body.as_deref())?;
            Ok(if json {
                pretty(&json!({ "id": id }))
            } else {
                id
            })
        }
        NotesCmd::Append { id, text } => {
            let (text, _) = read(text)?;
            notes::append(&store, id, &text)?;
            Ok(String::new())
        }
    }
}

fn list(found: Vec<exodus_core::notes::NoteSummary>, json: bool) -> Done {
    if json {
        return Ok(pretty(&Value::Array(
            found.iter().map(notes::summary_json).collect(),
        )));
    }
    if found.is_empty() {
        return Ok(t!("cli.notes.none").to_owned());
    }
    let now = now();
    let lines: Vec<String> = found
        .iter()
        .map(|n| {
            let secs = notes::summary_json(n)["modified"]
                .as_i64()
                .unwrap_or_default();
            let title = if n.title.is_empty() { &n.id } else { &n.title };
            format!("{:<32} {}", title, relative(secs, now)) // no-i18n: formato
        })
        .collect();
    Ok(lines.join("\n"))
}

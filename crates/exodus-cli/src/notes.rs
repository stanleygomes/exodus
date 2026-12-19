//! As notas do Exodus sem janela (`exodus notes`): os mesmos arquivos
//! Markdown de `~/.config/exodus/notes/` (`exodus_core::notes`). A
//! gravação é atômica e o app aberto vê a mudança como edição externa.

use std::time::UNIX_EPOCH;

use exodus_core::config::Paths;
use exodus_core::notes::{NoteError, NoteStore, NoteSummary};
use serde_json::{Value, json};

/// O pedido de `exodus notes`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotesCmd {
    /// Todas, da mais recente.
    List,
    /// As que têm todas as palavras (título primeiro).
    Search(String),
    /// O texto de uma.
    Show(String),
    /// Cria com o título; o corpo, se veio, vai depois do cabeçalho.
    New {
        /// Título (vira o nome do arquivo).
        title: String,
        /// O corpo.
        body: Option<crate::args::Input>,
    },
    /// Acrescenta texto no fim.
    Append {
        /// A nota.
        id: String,
        /// O texto.
        text: crate::args::Input,
    },
}

/// A pasta das notas do usuário.
pub fn store() -> Result<NoteStore, NoteError> {
    let paths = Paths::from_env().map_err(|e| NoteError::Io(std::io::Error::other(e)))?;
    NoteStore::new(paths.notes_dir())
}

/// Uma nota da lista em JSON.
#[must_use]
pub fn summary_json(n: &NoteSummary) -> Value {
    let modified = n
        .modified
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    json!({ "id": n.id, "title": n.title, "modified": modified, "preview": n.preview })
}

/// Cria a nota com o corpo; devolve o id.
pub fn create(store: &NoteStore, title: &str, body: Option<&str>) -> Result<String, NoteError> {
    let note = store.create(title)?;
    if let Some(body) = body.filter(|b| !b.trim().is_empty()) {
        let head = store.read(&note.id)?;
        store.write(&note.id, &format!("{head}{}\n", body.trim_end()))?;
    }
    Ok(note.id)
}

/// Acrescenta `text` numa linha nova no fim.
pub fn append(store: &NoteStore, id: &str, text: &str) -> Result<(), NoteError> {
    let mut content = store.read(id)?;
    if !content.is_empty() && !content.ends_with('\n') {
        content.push('\n');
    }
    content.push_str(text.trim_end());
    content.push('\n');
    store.write(id, &content)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cria_com_corpo_e_acrescenta() {
        let dir = tempfile::tempdir().unwrap();
        let store = NoteStore::new(dir.path()).unwrap();
        let id = create(&store, "Deploy", Some("passo 1\n")).unwrap();
        append(&store, &id, "passo 2").unwrap();
        assert_eq!(store.read(&id).unwrap(), "# Deploy\n\npasso 1\npasso 2\n");
        let again = create(&store, "Deploy", None).unwrap();
        assert_ne!(again, id);
        let list: Vec<Value> = store.list().unwrap().iter().map(summary_json).collect();
        assert_eq!(list.len(), 2);
        assert!(matches!(
            append(&store, "nada", "x"),
            Err(NoteError::NotFound(_))
        ));
    }
}

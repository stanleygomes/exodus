//! Notas na busca global (Ctrl+Shift+K): itens `Item::note` do
//! `exodus_core::search` lidos da pasta quando a busca abre, numa thread
//! de fundo (a busca abre na hora com as abas; as notas chegam depois).
//! Não cria o painel nem a vista das notas.

use std::collections::HashMap;
use std::path::Path;

use exodus_core::notes::NoteStore;
use exodus_core::search::Item;

/// Notas lidas no máximo (as mais recentes).
const MAX_NOTES: usize = 2000;
/// Conteúdo indexado por nota, em bytes (o começo basta para achar).
const MAX_CONTENT: u64 = 64 * 1024;

/// Título e prévia de uma nota, para a linha do resultado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteInfo {
    /// Título.
    pub title: String,
    /// Primeira linha do corpo.
    pub preview: String,
}

/// Itens das notas de `dir` e o título/prévia de cada uma (pelo ID).
/// Pasta ilegível = nenhuma nota (a busca de abas segue funcionando).
/// Lê o disco: chame fora da thread da UI.
#[must_use]
pub fn search_items(dir: &Path) -> (Vec<Item>, HashMap<String, NoteInfo>) {
    let notes = match NoteStore::new(dir).and_then(|s| Ok((s.list()?, s))) {
        Ok(pair) => pair,
        Err(e) => {
            tracing::debug!(error = %e, "busca: notas ilegíveis");
            return (Vec::new(), HashMap::new());
        }
    };
    let (list, store) = notes;
    let mut items = Vec::new();
    let mut info = HashMap::new();
    for note in list.into_iter().take(MAX_NOTES) {
        // Só o começo: uma nota de 2 MB custa o mesmo que uma curta.
        let content = store.read_head(&note.id, MAX_CONTENT).unwrap_or_default();
        let title = if note.title.is_empty() {
            t!("notes.untitled").to_owned()
        } else {
            note.title
        };
        items.push(Item::note(&note.id, &title, &content));
        let entry = NoteInfo {
            title,
            preview: note.preview,
        };
        info.insert(note.id, entry);
    }
    (items, info)
}

#[cfg(test)]
mod tests {
    use exodus_core::search::Index;

    use super::*;

    #[test]
    fn notas_entram_no_grupo_notas() {
        let dir = tempfile::tempdir().unwrap();
        let store = NoteStore::new(dir.path()).unwrap();
        let a = store.create("Receita de pão").unwrap();
        store
            .write(&a.id, "# Receita de pão\n\nfarinha e fermento")
            .unwrap();
        store.create("Outra").unwrap();
        let (items, info) = search_items(dir.path());
        assert_eq!(items.len(), 2);
        assert_eq!(info[&a.id].title, "Receita de pão");
        let index = Index::new(items);
        let hits = index.search("fermento", 8);
        assert!(hits.tabs_and_sessions.is_empty());
        assert_eq!(hits.notes.len(), 1);
        assert_eq!(hits.notes[0].id, a.id);
    }

    #[test]
    fn pasta_ruim_nao_quebra_a_busca() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("arquivo");
        std::fs::write(&file, "x").unwrap();
        let (items, info) = search_items(&file);
        assert!(items.is_empty() && info.is_empty());
    }
}

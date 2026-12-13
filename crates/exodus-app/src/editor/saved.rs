//! A lista das abas de editor, salva em `~/.local/state/exodus/editors.json`
//! e restaurada na abertura **sem ler os arquivos**: cada aba volta para a
//! sua sessão, na mesma posição, e o arquivo só é lido quando ela é
//! focada. Sem GPUI.
//!
//! Sessão que ainda não apareceu (host fora do ar) fica guardada: a aba
//! volta quando a sessão chegar; nada se perde por um host offline.

use std::path::{Path, PathBuf};

use exodus_proto::{SessionId, WindowId};
use serde_json::{Value, json};

use crate::workspace::editors::editor_tab;
use crate::workspace::{TabKey, Workspace};

/// Nome do arquivo na pasta de estado.
pub const FILE: &str = "editors.json";

/// Uma aba de editor guardada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedTab {
    /// ID local da aba (`local:editor:…`).
    pub id: String,
    /// Host.
    pub host: String,
    /// Sessão.
    pub session: String,
    /// Posição entre as abas da sessão.
    pub pos: usize,
    /// Caminho absoluto.
    pub path: String,
    /// Linha do cursor (0 = a primeira).
    pub line: u32,
}

/// O arquivo da lista dentro da pasta de estado.
#[must_use]
pub fn file_in(state_dir: &Path) -> PathBuf {
    state_dir.join(FILE)
}

/// Lê a lista; arquivo ausente ou quebrado = vazia (o quebrado vira
/// `editors.json.bak`).
#[must_use]
pub fn load(file: &Path) -> Vec<SavedTab> {
    let Ok(text) = std::fs::read_to_string(file) else {
        return Vec::new();
    };
    let Ok(v) = serde_json::from_str::<Value>(&text) else {
        // Guarda o quebrado antes que a próxima gravação o sobrescreva.
        let bak = file.with_extension("json.bak");
        if let Err(e) = std::fs::rename(file, &bak) {
            tracing::warn!(error = %e, "lista ilegível não foi para o .bak");
        }
        tracing::warn!("lista das abas de editor ilegível (.bak); começando vazia");
        return Vec::new();
    };
    v.get("tabs")
        .and_then(Value::as_array)
        .map(|tabs| tabs.iter().filter_map(parse).collect())
        .unwrap_or_default()
}

fn parse(v: &Value) -> Option<SavedTab> {
    let s = |k: &str| v.get(k)?.as_str().map(str::to_owned);
    let n = |k: &str| v.get(k).and_then(Value::as_u64).unwrap_or(0);
    Some(SavedTab {
        id: s("id").filter(|i| i.starts_with(crate::workspace::LOCAL_PREFIX))?,
        host: s("host")?,
        session: s("session")?,
        pos: usize::try_from(n("pos")).unwrap_or(0),
        path: s("path")?,
        line: u32::try_from(n("line")).unwrap_or(0),
    })
}

/// Grava a lista (arquivo temporário + `rename`).
pub fn save(file: &Path, tabs: &[SavedTab]) -> std::io::Result<()> {
    let list: Vec<Value> = tabs
        .iter()
        .map(|t| {
            json!({
                "id": t.id, "host": t.host, "session": t.session,
                "pos": t.pos, "path": t.path, "line": t.line,
            })
        })
        .collect();
    let text = serde_json::to_string_pretty(&json!({ "version": 1, "tabs": list }))
        .map_err(std::io::Error::other)?;
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = file.with_extension("json.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, file)
}

/// Põe no modelo as abas guardadas cuja sessão já tem as abas do Rex
/// (sem elas a posição se perderia), tirando-as de `pending`; as outras
/// esperam. Não lê nenhum arquivo.
pub fn restore(ws: &mut Workspace, pending: &mut Vec<SavedTab>) -> Vec<TabKey> {
    let mut placed = Vec::new();
    pending.sort_by_key(|t| t.pos);
    pending.retain(|t| {
        let session = SessionId(t.session.clone());
        let ready = ws.session(&t.host, &session).is_some_and(|s| {
            s.tabs
                .iter()
                .any(|t| t.kind == crate::workspace::TabKind::Terminal)
        });
        if !ready {
            return true;
        }
        let home = std::env::var("HOME").ok();
        let tab = editor_tab(WindowId(t.id.clone()), &t.path, home.as_deref());
        placed.extend(ws.add_editor(&t.host, &session, tab, Some(t.pos)));
        false
    });
    placed
}

/// A lista atual para gravar (`line` = linha do cursor de cada aba, se
/// a vista existir), mais as que ainda esperam a sessão.
#[must_use]
pub fn snapshot(
    ws: &Workspace,
    pending: &[SavedTab],
    line: impl Fn(&TabKey) -> Option<u32>,
    previous: &[SavedTab],
) -> Vec<SavedTab> {
    let mut out: Vec<SavedTab> = ws
        .editors()
        .into_iter()
        .map(|(key, path, pos)| {
            let id = key.window.as_str().to_owned();
            let old = previous.iter().find(|t| t.id == id).map_or(0, |t| t.line);
            SavedTab {
                line: line(&key).unwrap_or(old),
                id,
                host: key.host.clone(),
                session: key.session.as_str().to_owned(),
                pos,
                path,
            }
        })
        .collect();
    out.extend(pending.iter().cloned());
    out
}

/// As abas que perderam a sessão e esperam outra do host, para a lista
/// gravada continuar com elas (na sessão de antes).
#[must_use]
pub fn stranded(ws: &Workspace, previous: &[SavedTab]) -> Vec<SavedTab> {
    ws.stranded()
        .map(|(key, path)| {
            let id = key.window.as_str().to_owned();
            let old = previous.iter().find(|t| t.id == id);
            SavedTab {
                line: old.map_or(0, |t| t.line),
                pos: old.map_or(0, |t| t.pos),
                id,
                host: key.host.clone(),
                session: key.session.as_str().to_owned(),
                path: path.to_owned(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(n: usize, session: &str) -> SavedTab {
        SavedTab {
            id: format!("local:editor:{n}"),
            host: "local".into(),
            session: session.into(),
            pos: n,
            path: format!("/tmp/x/{n}.rs"),
            line: 7,
        }
    }

    #[test]
    fn ida_e_volta_e_arquivo_quebrado() {
        let dir = tempfile::tempdir().unwrap();
        let file = file_in(&dir.path().join("exodus"));
        assert!(load(&file).is_empty(), "sem arquivo = vazia");
        let tabs = vec![tab(1, "session:a"), tab(2, "session:b")];
        save(&file, &tabs).unwrap();
        assert_eq!(load(&file), tabs);
        std::fs::write(&file, "{ quebrado").unwrap();
        assert!(load(&file).is_empty());
        let bak = file.with_extension("json.bak");
        assert_eq!(std::fs::read_to_string(&bak).unwrap(), "{ quebrado");
        assert!(!file.exists(), "o quebrado sai do caminho antes de gravar");
        std::fs::write(
            &file,
            r#"{"tabs":[{"id":"window:1","host":"h","session":"s","path":"/a"}]}"#,
        )
        .unwrap();
        assert!(load(&file).is_empty(), "ID que não é local é ignorado");
    }

    #[test]
    fn restaura_na_sessao_e_espera_a_que_falta() {
        let mut ws = Workspace::new();
        ws.add_host("local", "local");
        let view: exodus_proto::SessionView = serde_json::from_value(json!({
            "revision": 1, "session_id": "session:a", "label": "a",
            "active_window_id": null,
            "windows": [
                { "window_id": "window:1", "label": "", "focused_block_id": "block:1", "layers": [] },
                { "window_id": "window:2", "label": "", "focused_block_id": "block:2", "layers": [] },
            ],
        }))
        .unwrap();
        let mut pending = vec![tab(1, "session:a")];
        assert!(
            restore(&mut ws, &mut pending).is_empty(),
            "sem as abas do Rex, espera"
        );
        let _ = ws.apply_view("local", &view);
        pending.push(tab(1, "session:sumiu"));
        let placed = restore(&mut ws, &mut pending);
        assert_eq!(placed.len(), 1);
        assert_eq!(pending.len(), 1, "a da sessão ausente espera");
        let editors = ws.editors();
        assert_eq!(
            (editors[0].1.as_str(), editors[0].2),
            ("/tmp/x/1.rs", 1),
            "na posição salva"
        );
        let _ = ws.apply_view("local", &view);
        assert_eq!(ws.editors()[0].2, 1, "view nova mantém a posição");
        let snap = snapshot(&ws, &pending, |_| Some(3), &[]);
        assert_eq!(snap.len(), 2);
        assert_eq!(snap[0].line, 3);
        assert_eq!(snap[1].session, "session:sumiu");
    }
}

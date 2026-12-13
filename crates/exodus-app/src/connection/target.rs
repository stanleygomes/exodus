//! Qual sessão e qual bloco a janela mostra.

use anyhow::Result;
use exodus_proto::{BlockId, Control, SessionId, SessionSummary, SessionView, shell_layout};
use serde_json::Value;

/// Rótulo da sessão criada quando o server não tem nenhuma.
pub const NEW_SESSION_LABEL: &str = "exodus";

/// O terminal mostrado: sessão + bloco focado da aba ativa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// Sessão.
    pub session: SessionId,
    /// Bloco de terminal.
    pub block: BlockId,
    /// Rótulo da sessão.
    pub label: String,
}

/// A sessão (ou o terminal dela) não existe no server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gone(pub String);

impl std::fmt::Display for Gone {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Gone {}

/// Como achar a sessão.
#[derive(Debug, Clone, Default)]
pub struct Pick {
    /// ID ou rótulo; `None` = a primeira.
    pub session: Option<String>,
    /// Opções do shell ao criar sessão (ex.: `{"shell":"/bin/sh"}`);
    /// `None` = shell de login do usuário.
    pub shell_options: Option<Value>,
}

/// Escolhe (ou cria) a sessão, faz `session.attach` e acha o bloco.
pub async fn open(control: &Control, pick: &Pick) -> Result<Target> {
    let sessions = control.list_sessions().await?;
    let session = match choose(&sessions, pick.session.as_deref()) {
        Some(s) => s.clone(),
        None if pick.session.is_some() => {
            let wanted = pick.session.as_deref().unwrap_or("");
            return Err(Gone(t!("error.session_not_found", name = wanted)).into());
        }
        None => create(control, pick).await?,
    };
    let attached = control.attach(&session.session_id).await?;
    let block = focused_block(&attached.view)
        .ok_or_else(|| Gone(t!("error.session_no_terminal").to_owned()))?;
    Ok(Target {
        session: session.session_id,
        block,
        label: session.label,
    })
}

async fn create(control: &Control, pick: &Pick) -> Result<SessionSummary> {
    let layout = shell_layout(pick.shell_options.clone());
    let created = control
        .create_session(NEW_SESSION_LABEL, vec![layout])
        .await?;
    Ok(SessionSummary {
        session_id: created.session_id,
        label: NEW_SESSION_LABEL.to_owned(),
    })
}

/// Sessão por ID ou rótulo; sem pedido, a primeira.
#[must_use]
pub fn choose<'a>(
    sessions: &'a [SessionSummary],
    wanted: Option<&str>,
) -> Option<&'a SessionSummary> {
    match wanted {
        None => sessions.first(),
        Some(w) => sessions
            .iter()
            .find(|s| s.session_id.as_str() == w)
            .or_else(|| sessions.iter().find(|s| s.label == w)),
    }
}

/// Bloco que recebe digitação na aba ativa (ou o primeiro que achar).
#[must_use]
pub fn focused_block(view: &SessionView) -> Option<BlockId> {
    let active = view
        .windows
        .iter()
        .find(|w| w.window_id.is_some() && w.window_id == view.active_window_id)
        .or_else(|| view.windows.first())?;
    active.focused_block_id.clone().or_else(|| {
        active
            .layers
            .iter()
            .flat_map(|l| l.blocks.iter())
            .find_map(|b| b.block_id.clone())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(id: &str, label: &str) -> SessionSummary {
        SessionSummary {
            session_id: SessionId(id.into()),
            label: label.into(),
        }
    }

    #[test]
    fn escolhe_por_id_rotulo_ou_primeira() {
        let all = [s("session:a", "dev"), s("session:b", "ops")];
        assert_eq!(choose(&all, None).map(|x| x.label.as_str()), Some("dev"));
        assert_eq!(
            choose(&all, Some("ops")).map(|x| x.label.as_str()),
            Some("ops")
        );
        assert_eq!(
            choose(&all, Some("session:b")).map(|x| x.label.as_str()),
            Some("ops")
        );
        assert!(choose(&all, Some("nada")).is_none());
        assert!(choose(&[], None).is_none());
    }
}

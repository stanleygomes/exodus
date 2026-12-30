//! A pasta do agente num host remoto (PLAN § 7.9), só pelo Rex: nada é
//! digitado no terminal além do comando do agente. Preparar = listar o que
//! já existe lá, achar a CLI do Exodus e subir as sementes num tar pelo
//! bloco fs; ler = baixar o que o perfil mostra para uma cópia local.
//!
//! As funções são futures que rodam em qualquer executor (as do
//! `exodus-proto` fazem a rede em threads delas); abrir o tar é bloqueante
//! e quem chama põe no fundo.

use std::path::{Path, PathBuf};

use exodus_core::config::Moses;
use exodus_core::moses::Home;
use exodus_core::moses::bundle::{self, REMOTE_DIR};
use exodus_core::moses::seed::{Setup, seeds};
use exodus_proto::{BlockId, Control, SessionId, TarShape};

use super::snapshot::Snapshot;

/// Onde a CLI do Exodus costuma estar num Linux (o `.deb`, o tarball e o
/// `make install`). Fora daqui, o host fica sem rotinas.
const EXODUS_DIRS: [&str; 3] = ["~/.local/bin", "/usr/local/bin", "/usr/bin"];

/// Um terminal da sessão do agente no host (o `list_dir` é dele).
#[derive(Debug, Clone)]
pub struct Place {
    /// A conexão com o host.
    pub control: Control,
    /// A sessão do agente.
    pub session: SessionId,
    /// Um terminal dela.
    pub block: BlockId,
}

/// O que a preparação achou.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prepared {
    /// A pasta lá, absoluta.
    pub dir: PathBuf,
    /// A CLI do Exodus lá, se tem (sem ela, não há rotinas).
    pub exodus: Option<String>,
}

/// O caminho da pasta como o Rex lê (`~` = o home de lá).
fn tilde_dir() -> String {
    format!("~/{REMOTE_DIR}")
}

/// Sobe as regras e o que falta da pasta. `SOUL.md` e `MEMORY.md` que já
/// existem lá ficam como estão.
///
/// # Errors
/// O texto do que falhou (host que caiu, disco cheio, permissão).
pub async fn prepare(place: Place, agent: Moses) -> Result<Prepared, String> {
    let Place {
        control,
        session,
        block,
    } = place;
    let listing = control
        .list_dir(&session, &block, &tilde_dir(), true)
        .await
        .map_err(|e| e.to_string())?;
    let present: Vec<String> = if listing.status == "ok" {
        listing.entries.into_iter().map(|e| e.name).collect()
    } else {
        Vec::new()
    };
    let exodus = find_exodus(&control, &session, &block).await;
    let all = seeds(&Setup {
        exodus: exodus.as_deref(),
        agent: &agent,
    });
    let pack = bundle::pack(&all, &present).map_err(|e| e.to_string())?;
    let shape = TarShape {
        roots: pack.roots,
        entries: pack.entries,
        size: pack.size,
    };
    let fs = fs_block(&control, &session).await?;
    let sent = control.fs_upload(&session, &fs, "~", pack.tar, shape).await;
    close(&control, &session, &fs).await;
    sent.map_err(|e| e.to_string())?;
    let dir = match listing.home.as_str() {
        "" => PathBuf::from(&listing.path),
        home => Path::new(home).join(REMOTE_DIR),
    };
    Ok(Prepared { dir, exodus })
}

/// A CLI do Exodus no host, pelo nome exato numa das pastas de sempre.
async fn find_exodus(control: &Control, session: &SessionId, block: &BlockId) -> Option<String> {
    for dir in EXODUS_DIRS {
        let Ok(found) = control.list_dir_prefix(session, block, dir, "exodus").await else {
            continue;
        };
        if found.status == "ok" && found.entries.iter().any(|e| e.name == "exodus" && e.file) {
            return Some(format!("{}/exodus", found.path.trim_end_matches('/')));
        }
    }
    tracing::info!("moses: host sem a CLI do Exodus, sem rotinas");
    None
}

/// Um bloco fs na sessão. O app vê os hosts com `attach_all`, e o Rex só
/// dá o ticket da transferência a quem anexou a sessão em si
/// (`session.attach`; repetir não faz mal).
async fn fs_block(control: &Control, session: &SessionId) -> Result<BlockId, String> {
    control.attach(session).await.map_err(|e| e.to_string())?;
    control
        .new_fs_block(session)
        .await
        .map_err(|e| e.to_string())
}

async fn close(control: &Control, session: &SessionId, fs: &BlockId) {
    if let Err(e) = control.close_block(session, fs).await {
        tracing::debug!(error = %e, "moses: bloco fs não fechou");
    }
}

/// O que desceu: os tars, ainda fechados.
#[derive(Debug, Default)]
pub struct Fetched {
    /// Os `.md` da pasta (`SOUL.md`, `MEMORY.md` e as regras).
    main: Vec<u8>,
    /// `routines/`, se existe.
    routines: Option<Vec<u8>>,
    /// As execuções de cada rotina (`<start>.json`), por id.
    runs: Vec<(String, Vec<u8>)>,
}

/// Baixa o que o perfil mostra. `dir` é a pasta lá.
///
/// # Errors
/// O texto do que falhou.
pub async fn fetch(control: Control, session: SessionId, dir: PathBuf) -> Result<Fetched, String> {
    let fs = fs_block(&control, &session).await?;
    let result = fetch_with(&control, &session, &fs, &dir).await;
    close(&control, &session, &fs).await;
    result
}

async fn fetch_with(
    control: &Control,
    session: &SessionId,
    fs: &BlockId,
    dir: &Path,
) -> Result<Fetched, String> {
    let at = |name: &str| dir.join(name).to_string_lossy().into_owned();
    // Cada parte à parte: o que o dono apagou lá não esconde o resto (um
    // caminho que não acha nada falha o download inteiro). As regras
    // sempre existem depois de abrir, então `*.md` acha algo.
    let main = control
        .fs_download(session, fs, &[at("*.md")], false)
        .await
        .map_err(|e| e.to_string())?;
    let routines = control
        .fs_download(session, fs, &[at("routines")], true)
        .await
        .ok();
    let mut runs = Vec::new();
    let ids = routines
        .as_deref()
        .map(bundle::routine_ids)
        .unwrap_or_default();
    for id in ids {
        let pattern = [at(&format!("runs/{id}/*.json"))];
        // Rotina que nunca rodou não tem nada: o download falha e tudo bem.
        if let Ok(tar) = control.fs_download(session, fs, &pattern, false).await {
            runs.push((id, tar));
        }
    }
    Ok(Fetched {
        main,
        routines,
        runs,
    })
}

/// Abre o que desceu em `copy` (apagada antes) e lê como o perfil mostra.
/// Bloqueante.
///
/// # Errors
/// Quando a cópia não grava.
pub fn open(fetched: &Fetched, copy: &Path, dir: &Path) -> Result<Snapshot, String> {
    let _ = std::fs::remove_dir_all(copy);
    bundle::unpack(&fetched.main, copy).map_err(|e| e.to_string())?;
    if let Some(tar) = &fetched.routines {
        bundle::unpack(tar, copy).map_err(|e| e.to_string())?;
    }
    for (id, tar) in &fetched.runs {
        bundle::unpack(tar, &copy.join("runs").join(id)).map_err(|e| e.to_string())?;
    }
    Ok(Snapshot::load_copy(&Home::at(copy.to_owned()), dir))
}

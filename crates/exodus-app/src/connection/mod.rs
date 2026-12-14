//! Cola entre o protocolo (`exodus-proto`) e o motor (`exodus-term`), sem
//! GPUI: conectar, escolher o terminal, aplicar o stream no `Term`.

mod autostart;
mod feed;
mod target;
mod theme;

pub use autostart::{Local, ensure, ensure_local};
pub use feed::{Applied, apply};
pub use target::{Gone, NEW_SESSION_LABEL, Pick, Target, choose, focused_block, open};
pub use theme::{parse_hex, parse_palette_entry, to_term_theme};

use anyhow::Result;
use exodus_proto::{ClientInfo, Control, DataStream, Endpoint, ErrorKind};

/// Quem o Exodus diz ser no `hello`.
#[must_use]
pub fn client_info() -> ClientInfo {
    ClientInfo::default()
}

/// Abre o control (numa thread auxiliar; serve em qualquer executor).
pub async fn connect(endpoint: Endpoint, token: Option<String>) -> Result<Control> {
    Ok(Control::connect_async(endpoint, client_info(), token).await?)
}

/// Pede um ticket e abre o data stream do bloco.
pub async fn open_stream(control: &Control, target: &Target) -> Result<DataStream> {
    let ticket = control.data_connect(&target.session, &target.block).await?;
    Ok(DataStream::open_async(control.endpoint().clone(), ticket).await?)
}

/// A sessão ou o bloco sumiu do server: reconectar não adianta.
#[must_use]
pub fn is_gone(e: &anyhow::Error) -> bool {
    e.chain().any(|cause| {
        if cause.downcast_ref::<Gone>().is_some() {
            return true;
        }
        matches!(
            cause.downcast_ref::<exodus_proto::Error>(),
            Some(exodus_proto::Error::Server(s))
                if matches!(s.kind(), ErrorKind::SessionNotFound | ErrorKind::NotFound)
        )
    })
}

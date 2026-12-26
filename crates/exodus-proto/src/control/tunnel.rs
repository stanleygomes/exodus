//! Ports and tunnels on the control connection: the ports a terminal's
//! programs listen on, and the `com.superlogical.tunnel` blocks that
//! forward connections (`rex forward`).
//!
//! A dial tunnel (`ssh -L`) is a detached block in a session. This
//! client listens on its own machine and, for every connection it
//! accepts, opens a `rex.data.bytes.v1` stream to the block (see
//! `data::tunnel`); the server connects that stream to the block's
//! target. Captured from `rex forward new` (2026-12-26).

use std::future::Future;

use serde::Deserialize;
use serde_json::{Value, json};

use super::Control;
use crate::error::Result;
use crate::event::TerminalPorts;
use crate::ids::{BlockId, ClientId, SessionId};

/// Creator of tunnel blocks.
pub const TUNNEL_CREATOR: &str = "com.superlogical.tunnel";
/// Flavor of a tunnel that connects to a fixed target (`ssh -L`).
pub const DIAL_FLAVOR: &str = "com.superlogical.tunnel.dial";

/// A block as `session.list_blocks` describes it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct BlockSummary {
    /// Block ID.
    pub block_id: BlockId,
    /// Label (`fwd -L ...` for the CLI's tunnels).
    #[serde(default)]
    pub label: String,
    /// Creator, such as [`TUNNEL_CREATOR`].
    #[serde(default)]
    pub creator_name: String,
    /// Flavor, such as [`DIAL_FLAVOR`].
    #[serde(default)]
    pub flavor: String,
    /// `window` or `detached`.
    #[serde(default)]
    pub placement: String,
    /// Client that owns it now, if any.
    pub owner: Option<ClientId>,
}

impl BlockSummary {
    /// A dial tunnel (`ssh -L`)?
    #[must_use]
    pub fn is_dial_tunnel(&self) -> bool {
        self.flavor == DIAL_FLAVOR
    }
}

#[derive(Deserialize)]
struct Blocks {
    #[serde(default, deserialize_with = "super::session::null_vec")]
    blocks: Vec<BlockSummary>,
}

/// `com.superlogical.tunnel.info`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TunnelInfo {
    /// `dial` or `listen`.
    #[serde(default)]
    pub flavor: String,
    /// Dial: the `host:port` (or socket path) it connects to.
    pub target: Option<String>,
    /// Dial: where the owner said it listens, such as `127.0.0.1:8010`.
    pub client_address: Option<String>,
    /// The client that owned it last (kept after it lost its owner).
    pub last_owner: Option<ClientId>,
    /// Connections being relayed now.
    #[serde(default)]
    pub connections: u64,
}

impl TunnelInfo {
    /// The port on the server side of a dial tunnel (`target`'s port).
    #[must_use]
    pub fn target_port(&self) -> Option<u16> {
        port_of(self.target.as_deref()?)
    }

    /// The port the owner listens on (`client_address`'s port).
    #[must_use]
    pub fn local_port(&self) -> Option<u16> {
        port_of(self.client_address.as_deref()?)
    }
}

/// The port at the end of `host:port` (`[::1]:80` too).
fn port_of(addr: &str) -> Option<u16> {
    addr.rsplit_once(':')?.1.parse().ok()
}

impl Control {
    /// `terminal.ports`: what the terminal's programs listen on now.
    pub fn terminal_ports(
        &self,
        session: &SessionId,
        block: &BlockId,
    ) -> impl Future<Output = Result<TerminalPorts>> + Send + use<> {
        let fut = self.block_method(
            session,
            block,
            "com.superlogical.terminal.ports",
            Value::Null,
        );
        async move { Ok(serde_json::from_value(fut.await?)?) }
    }

    /// `session.list_blocks`: every block, detached ones included.
    pub fn list_blocks(
        &self,
        session: &SessionId,
    ) -> impl Future<Output = Result<Vec<BlockSummary>>> + Send + use<> {
        let fut = self.call::<Blocks>("session.list_blocks", json!({ "session_id": session }));
        async move { Ok(fut.await?.blocks) }
    }

    /// Creates a dial tunnel block to `host:port` on the server's side.
    /// `client_address` is where this client will listen (shown to people).
    pub fn new_dial_tunnel(
        &self,
        session: &SessionId,
        host: &str,
        port: u16,
        client_address: &str,
    ) -> impl Future<Output = Result<BlockId>> + Send + use<> {
        let p = json!({
            "session_id": session,
            "flavor": DIAL_FLAVOR,
            "options": { "host": host, "port": port, "client_address": client_address },
            "label": format!("fwd -L {client_address}:{host}:{port}"),
        });
        let fut = self.call::<Created>("session.new_block", p);
        async move { Ok(fut.await?.block_id) }
    }

    /// `com.superlogical.tunnel.info`.
    pub fn tunnel_info(
        &self,
        session: &SessionId,
        block: &BlockId,
    ) -> impl Future<Output = Result<TunnelInfo>> + Send + use<> {
        let fut = self.block_method(session, block, "com.superlogical.tunnel.info", Value::Null);
        async move { Ok(serde_json::from_value(fut.await?)?) }
    }

    /// `session.list_clients`: the clients attached to the session.
    pub fn list_clients(
        &self,
        session: &SessionId,
    ) -> impl Future<Output = Result<Vec<ClientSummary>>> + Send + use<> {
        let fut = self.call::<Clients>("session.list_clients", json!({ "session_id": session }));
        async move { Ok(fut.await?.clients) }
    }

    /// `block.close`: for a tunnel, whoever carries it stops.
    pub fn close_block(
        &self,
        session: &SessionId,
        block: &BlockId,
    ) -> impl Future<Output = Result<()>> + Send + use<> {
        let fut = self.request(
            "block.close",
            json!({ "session_id": session, "block_id": block }),
        );
        async move { fut.await.map(|_| ()) }
    }
}

/// A client attached to a session (`session.list_clients`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ClientSummary {
    /// Client ID.
    pub client_id: Option<ClientId>,
    /// What the client says about itself.
    #[serde(default)]
    pub info: ClientSelf,
    /// `connected`, or `lost` while it may still come back.
    #[serde(default)]
    pub connection_state: String,
}

/// The `info` of [`ClientSummary`].
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
pub struct ClientSelf {
    /// Label, such as the machine's host name for the CLI.
    #[serde(default)]
    pub label: String,
    /// `app`, `cli`, `agent` or `other`.
    #[serde(default)]
    pub kind: String,
}

#[derive(Deserialize)]
struct Clients {
    #[serde(default, deserialize_with = "super::session::null_vec")]
    clients: Vec<ClientSummary>,
}

#[derive(Deserialize)]
struct Created {
    block_id: BlockId,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn info_ports() {
        let info: TunnelInfo = serde_json::from_value(json!({
            "flavor": "dial", "target": "localhost:18765",
            "client_address": "127.0.0.1:18766", "connections": 2
        }))
        .unwrap();
        assert_eq!(info.target_port(), Some(18765));
        assert_eq!(info.local_port(), Some(18766));
        assert_eq!(port_of("[::1]:80"), Some(80));
        assert_eq!(port_of("/run/app.sock"), None);
    }

    #[test]
    fn clients_carry_their_label() {
        let c: Clients = serde_json::from_value(json!({ "clients": [{
            "client_id": "client:1", "principal": {"kind": "peer"},
            "info": {"kind": "cli", "label": "stanley-pc"},
            "connected_at": "2026-12-26T00:00:00Z"
        }]}))
        .unwrap();
        assert_eq!(c.clients[0].info.label, "stanley-pc");
        assert_eq!(c.clients[0].connection_state, "");
    }

    #[test]
    fn blocks_list_reads_null() {
        let b: Blocks = serde_json::from_value(json!({ "blocks": null })).unwrap();
        assert!(b.blocks.is_empty());
    }
}

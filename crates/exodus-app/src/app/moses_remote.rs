//! O Moses num host remoto, na casca (dono, 2026-12-30): a conversa nova
//! espera a pasta subir pelo Rex e só então digita o agente; o perfil lê
//! uma cópia da pasta de lá (ao abrir, e de minuto em minuto pelo app); os
//! arquivos abrem no editor pelo host. Os hosts vão ao perfil para trocar.

use std::path::{Path, PathBuf};

use exodus_core::moses::MosesCommand;
use exodus_core::moses::bundle::REMOTE_DIR;
use exodus_proto::BlockId;
use gpui::{AppContext as _, Context, Window};

use super::{LOCAL_HOST, Root, TabKey};
use crate::moses::HostChoice;
use crate::moses::remote::{self, Place};
use crate::moses::snapshot::Snapshot;
use crate::workspace::HostStatus;

/// O que a casca guarda do remoto.
#[derive(Debug, Default)]
pub(super) struct RemoteSlot {
    /// O host que valia na última olhada (para notar a troca).
    host: String,
    /// A pasta lá, absoluta (da preparação ou do home da aba).
    dir: Option<PathBuf>,
    /// Uma leitura em andamento: não empilha outra.
    busy: bool,
    /// Os hosts passados ao perfil por último.
    hosts: Vec<HostChoice>,
}

impl RemoteSlot {
    /// Anota o host do começo (o primeiro quadro), sem contar como troca.
    pub(super) fn start(&mut self, now: &str) {
        if self.host.is_empty() {
            now.clone_into(&mut self.host);
        }
    }

    /// O host do agente agora é `now`: diz se mudou e esquece a pasta do
    /// anterior.
    pub(super) fn host_changed(&mut self, now: &str) -> bool {
        if self.host == now {
            return false;
        }
        now.clone_into(&mut self.host);
        self.dir = None;
        self.busy = false;
        true
    }
}

/// O nome de um host como pasta da cópia (`host:0193…` → `host-0193…`).
fn copy_name(host: &str) -> String {
    host.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

impl Root {
    /// A sessão nova no host remoto chegou: sobe a pasta e digita o agente.
    /// Se a pasta não subir, o agente abre mesmo assim (sem as regras) e o
    /// aviso diz por quê.
    pub(super) fn start_remote_moses(
        &mut self,
        key: &TabKey,
        block: &BlockId,
        cx: &mut Context<Self>,
    ) {
        let Some(control) = self.control(&key.host) else {
            return;
        };
        let agent = self.config.moses.clone();
        let Ok(cmd) = MosesCommand::parse(&agent.command) else {
            return;
        };
        let hello = t!("moses.hello", name = agent.name());
        let line = format!(
            "mkdir -p ~/{REMOTE_DIR} && cd ~/{REMOTE_DIR} && {}\n", // no-i18n: linha de shell
            cmd.interactive(agent.skip_permissions, &hello)
        );
        let place = Place {
            control,
            session: key.session.clone(),
            block: block.clone(),
        };
        let prep = cx.background_spawn(remote::prepare(place, agent));
        let (key, block) = (key.clone(), block.clone());
        cx.spawn(async move |this, cx| {
            let prepared = prep.await;
            let _ = this.update(cx, |r, cx| {
                r.remote_prepared(prepared, &key, &block, &line, cx)
            });
        })
        .detach();
    }

    /// A pasta subiu (ou não): guarda onde ela fica, avisa a falha e
    /// digita o agente de qualquer jeito.
    fn remote_prepared(
        &mut self,
        prepared: Result<remote::Prepared, String>,
        key: &TabKey,
        block: &BlockId,
        line: &str,
        cx: &mut Context<Self>,
    ) {
        match prepared {
            Ok(p) => self.moses.remote.dir = Some(p.dir),
            Err(e) => self.remote_failed(e, cx),
        }
        self.type_into_moses(key, block, line, cx);
        self.refresh_remote_moses(cx);
    }

    fn remote_failed(&mut self, error: String, cx: &mut Context<Self>) {
        tracing::warn!(error = %error, "moses: a pasta não subiu");
        let title = t!("moses.remote_failed", host = self.moses_host_label());
        self.show_notice(title, error, cx);
    }

    /// Relê a pasta do host remoto para o perfil (sem nada se o agente é
    /// daqui, ou se já há uma leitura em andamento).
    pub(super) fn refresh_remote_moses(&mut self, cx: &mut Context<Self>) {
        let Some(key) = self.moses_tab().filter(|k| k.host != LOCAL_HOST) else {
            return;
        };
        if self.moses.remote.busy {
            return;
        }
        let dir = self.moses.remote.dir.clone().or_else(|| {
            let home = self.ws.tab(&key)?.home.clone()?;
            Some(Path::new(&home).join(REMOTE_DIR))
        });
        let (Some(dir), Some(control)) = (dir, self.control(&key.host)) else {
            return;
        };
        let Some(cache) = self
            .live
            .read(cx)
            .store()
            .paths()
            .map(|p| p.cache_dir().to_owned())
        else {
            return;
        };
        let copy = cache.join("moses-hosts").join(copy_name(&key.host));
        self.moses.remote.busy = true;
        let session = key.session.clone();
        let task = cx.background_spawn(async move {
            let fetched = remote::fetch(control, session, dir.clone()).await?;
            remote::open(&fetched, &copy, &dir).map(|snap| (dir, snap))
        });
        let host = key.host;
        cx.spawn(async move |this, cx| {
            let read = task.await;
            let _ = this.update(cx, |r, cx| {
                if r.moses_host() != host {
                    return;
                }
                r.moses.remote.busy = false;
                match read {
                    Ok(shown) => r.show_remote_moses(Some(shown), cx),
                    Err(e) => tracing::warn!(error = %e, "moses: a pasta remota não leu"),
                }
            });
        })
        .detach();
    }

    /// Mostra no perfil a pasta remota, ou volta à local (`None`).
    pub(super) fn show_remote_moses(
        &mut self,
        shown: Option<(PathBuf, Snapshot)>,
        cx: &mut Context<Self>,
    ) {
        let Some(view) = self
            .panel
            .view
            .as_ref()
            .and_then(|p| p.read(cx).moses_view())
        else {
            return;
        };
        view.update(cx, |v, cx| v.show_remote(shown, cx));
    }

    /// Passa ao perfil os hosts para trocar, quando mudam.
    pub(super) fn push_moses_hosts(&mut self, cx: &mut Context<Self>) {
        let Some(view) = self
            .panel
            .view
            .as_ref()
            .and_then(|p| p.read(cx).moses_view())
        else {
            return;
        };
        let current = self.moses_host();
        let hosts: Vec<HostChoice> = self
            .ws
            .hosts
            .iter()
            .map(|h| HostChoice {
                id: h.id.clone(),
                label: h.label.clone(),
                online: h.status == HostStatus::Online,
                current: h.id == current,
            })
            .collect();
        if hosts != self.moses.remote.hosts {
            self.moses.remote.hosts.clone_from(&hosts);
            view.update(cx, |v, cx| v.set_hosts(hosts, cx));
        }
    }

    /// Um arquivo da pasta do agente: no cartão, se é daqui; no editor
    /// pelo host, se é de lá.
    pub(super) fn open_moses_file(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.moses_tab().filter(|k| k.host != LOCAL_HOST) {
            Some(key) => self.open_editor(path, None, Some(key), window, cx),
            None => self.open_file_card(path, None, window, cx),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn o_comeco_so_anota_o_host() {
        let mut slot = RemoteSlot::default();
        slot.start("local");
        slot.start("host:9");
        assert!(!slot.host_changed("local"));
        slot.dir = Some(PathBuf::from("/x"));
        assert!(slot.host_changed("host:1"));
        assert!(slot.dir.is_none());
    }

    #[test]
    fn o_id_do_host_vira_nome_de_pasta() {
        assert_eq!(copy_name("host:01a2-b"), "host-01a2-b");
    }
}

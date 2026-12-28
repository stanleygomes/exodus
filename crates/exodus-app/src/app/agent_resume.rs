//! Reabre os agentes depois de reiniciar o PC (dono, 2026-12-17), com a
//! conversa de antes. A regra e os comandos ficam em
//! `exodus_core::resume`; aqui só o ciclo:
//!
//! - agente rodando num bloco do host local, direto ou atrás de um wrapper:
//!   anota o comando que retoma a conversa dele (relê de tempos em tempos:
//!   `/clear` troca a conversa);
//! - o agente saiu com o Exodus olhando (volta o shell): esquece;
//! - depois de reiniciar (outro boot), o Rex devolve o bloco com o shell
//!   na mesma pasta: digita o comando anotado.
//!
//! Só o host local: os arquivos dos agentes de um host remoto ficam lá.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use exodus_core::detect::{ForegroundProcess, is_shell};
use exodus_core::resume::{Entry, ResumeStore, boot_id, command_for, shell_line};
use exodus_proto::{BlockId, SessionId};
use gpui::{AppContext as _, Context};

use super::{LOCAL_HOST, Root};

/// De quanto em quanto tempo relê a conversa de um agente que segue rodando.
const REFRESH: Duration = Duration::from_secs(30);

/// O estado da retomada nesta abertura do Exodus.
#[derive(Default)]
pub(super) struct AgentResume {
    started: bool,
    /// `resume.json`; `None` = sem pasta de estado ou sem boot id: desliga.
    file: Option<PathBuf>,
    boot: String,
    store: ResumeStore,
    /// Blocos com agente achado nesta abertura (o shell depois = saiu).
    seen: HashSet<BlockId>,
    /// Última leitura de cada bloco com processo: pid e quando (relê a
    /// cada [`REFRESH`]; não quer dizer que é agente).
    checked: HashMap<BlockId, (u32, Instant)>,
    /// Blocos em que já digitou a retomada (uma vez só).
    typed: HashSet<BlockId>,
}

impl Root {
    /// Depois de mudar o modelo: anota, esquece ou retoma os agentes.
    pub(super) fn sync_agent_resume(&mut self, cx: &mut Context<Self>) {
        if !self.resume.started {
            self.resume.started = true;
            self.load_resume(cx);
        }
        if self.resume.file.is_none() {
            return;
        }
        for (session, block, process) in self.ws.block_processes(LOCAL_HOST) {
            let Some(p) = process else { continue };
            // Não é shell: pode ser o agente ou um wrapper que o rodou
            // (`mia launch claude`); o core procura o agente entre os
            // filhos e diz se há o que retomar.
            if is_shell(&p) {
                self.on_shell(&session, &block, cx);
            } else {
                self.note_agent(block, p, cx);
            }
        }
    }

    fn load_resume(&mut self, cx: &mut Context<Self>) {
        let state = self
            .live
            .read(cx)
            .store()
            .paths()
            .map(|p| p.state_dir().to_path_buf());
        let (Some(state), Some(boot)) = (state, boot_id()) else {
            return;
        };
        let file = ResumeStore::path(&state);
        self.resume.store = ResumeStore::load(&file);
        self.resume.file = Some(file);
        self.resume.boot = boot;
    }

    /// Agente rodando: lê (fora da thread da UI) o comando que o retoma.
    fn note_agent(&mut self, block: BlockId, p: ForegroundProcess, cx: &mut Context<Self>) {
        let Some(pid) = p.pid else { return };
        let fresh = self
            .resume
            .checked
            .get(&block)
            .is_some_and(|(seen, at)| *seen == pid && at.elapsed() < REFRESH);
        if fresh {
            return;
        }
        self.resume
            .checked
            .insert(block.clone(), (pid, Instant::now()));
        let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
            return;
        };
        let read = cx.background_spawn(async move { command_for(&home, &p) });
        cx.spawn(async move |this, cx| {
            let Some(argv) = read.await else { return };
            let _ = this.update(cx, |r, _| {
                r.resume.seen.insert(block.clone());
                let entry = Entry {
                    argv,
                    boot: r.resume.boot.clone(),
                };
                if r.resume.store.set(block.as_str(), entry) {
                    r.save_resume();
                }
            });
        })
        .detach();
    }

    /// Shell no bloco: o agente que rodava saiu (esquece) ou o PC
    /// reiniciou com ele aberto (retoma).
    fn on_shell(&mut self, session: &SessionId, block: &BlockId, cx: &mut Context<Self>) {
        self.resume.checked.remove(block);
        if self.resume.seen.remove(block) {
            if self.resume.store.remove(block.as_str()) {
                self.save_resume();
            }
            return;
        }
        if self.resume.typed.contains(block) {
            return;
        }
        let pending = self.resume.store.pending(block.as_str(), &self.resume.boot);
        let Some(line) = pending.and_then(shell_line) else {
            return;
        };
        let Some(control) = self.control(LOCAL_HOST) else {
            return;
        };
        self.resume.typed.insert(block.clone());
        tracing::info!(block = %block, "retomando o agente de antes de reiniciar");
        let fut = control.write(session, block, &line);
        let block = block.clone();
        cx.spawn(async move |this, cx| match fut.await {
            Ok(_) => {
                let _ = this.update(cx, |r, _| {
                    if r.resume.store.remove(block.as_str()) {
                        r.save_resume();
                    }
                });
            }
            Err(e) => tracing::warn!(error = %e, "não digitou a retomada do agente"),
        })
        .detach();
    }

    fn save_resume(&self) {
        let Some(file) = &self.resume.file else {
            return;
        };
        if let Err(e) = self.resume.store.save(file) {
            tracing::warn!(error = %e, "resume.json não gravou");
        }
    }
}

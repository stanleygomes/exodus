//! Abas de editor na casca: abrir (na sessão da aba de onde veio, logo
//! depois dela), criar a vista só quando a aba é focada, ● de modificado,
//! fechar perguntando se há mudança e a lista salva em
//! `~/.local/state/exodus/editors.json`. A vista de editor não entra no
//! limite de terminais vivos ([`super::live::Lru`]): soltá-la perderia o
//! que não foi salvo.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use exodus_proto::WindowId;
use gpui::{AppContext, Context, Entity, SharedString, Subscription, Window};

use super::{LOCAL_HOST, Root};
use crate::editor::saved::{self, SavedTab};
use crate::editor::tab::{EditorTab, TabEvent};
use crate::settings::shortcuts::file_notice;
use crate::workspace::TabKey;
use crate::workspace::editors::{editor_id, editor_number, editor_tab};

/// As abas de editor vivas e a lista salva.
#[derive(Default)]
pub(super) struct EditorSlot {
    views: HashMap<TabKey, Entity<EditorTab>>,
    subs: HashMap<TabKey, Subscription>,
    /// Guardadas cuja sessão ainda não chegou.
    pending: Vec<SavedTab>,
    /// O que foi gravado por último (linha do cursor de abas sem vista).
    saved: Vec<SavedTab>,
    /// Linha e coluna para abrir, de abas ainda sem vista.
    goto: HashMap<TabKey, (u32, u32)>,
    next: u64,
    file: Option<PathBuf>,
    /// Arquivo pedido sem nenhuma aba para dar a sessão ("Editar atalhos"
    /// com o server vazio): abre quando a sessão criada chegar.
    waiting: Option<(PathBuf, Option<(u32, u32)>)>,
    /// A pasta das notas (arquivo dela abre em modo nota).
    pub(super) notes_dir: Option<PathBuf>,
}

impl EditorSlot {
    /// Lê a lista salva (só o JSON; nenhum arquivo é aberto).
    pub(super) fn load() -> Self {
        let paths = exodus_core::config::Paths::from_env().ok();
        let file = paths.as_ref().map(|p| saved::file_in(p.state_dir()));
        let list = file.as_deref().map(saved::load).unwrap_or_default();
        let next = list
            .iter()
            .filter_map(|t| editor_number(&t.id))
            .max()
            .map_or(1, |n| n + 1);
        Self {
            pending: list.clone(),
            saved: list,
            next,
            file,
            notes_dir: paths.as_ref().map(exodus_core::config::Paths::notes_dir),
            ..Self::default()
        }
    }

    /// A vista viva da aba.
    pub(super) fn view(&self, key: &TabKey) -> Option<&Entity<EditorTab>> {
        self.views.get(key)
    }

    /// A chave atual da aba de editor `id`.
    fn key_of(&self, id: &WindowId) -> Option<TabKey> {
        self.views.keys().find(|k| k.window == *id).cloned()
    }

    /// As abas com mudança não salva (●), em ordem estável.
    pub(super) fn modified(&self, cx: &gpui::App) -> Vec<TabKey> {
        let mut keys: Vec<TabKey> = self
            .views
            .iter()
            .filter(|(_, v)| v.read(cx).is_modified())
            .map(|(k, _)| k.clone())
            .collect();
        keys.sort_by(|a, b| a.window.as_str().cmp(b.window.as_str()));
        keys
    }

    /// Salva as notas com edição esperando o autosave (fechar o app).
    pub(super) fn flush_notes(&self, cx: &mut gpui::App) {
        for view in self.views.values() {
            if view.read(cx).is_note() {
                view.update(cx, |t, cx| {
                    t.flush_note(cx);
                });
            }
        }
    }

    /// Salva as abas `keys`; a primeira que não gravou (conflito, erro,
    /// só leitura), se houver.
    pub(super) fn save_all(&self, keys: &[TabKey], cx: &mut gpui::App) -> Option<TabKey> {
        let mut failed = None;
        for key in keys {
            let Some(view) = self.views.get(key) else {
                continue;
            };
            if !view.update(cx, EditorTab::save_now) && failed.is_none() {
                failed = Some(key.clone());
            }
        }
        failed
    }
}

impl Root {
    /// Põe no modelo as abas guardadas cuja sessão já chegou, as que
    /// perderam a sessão e esperavam uma, e acompanha as que mudaram de
    /// sessão (a vista segue a aba).
    pub(super) fn restore_editors(&mut self) {
        self.ws.place_stranded();
        self.follow_moved_editors();
        if self.editors.pending.is_empty() {
            return;
        }
        let placed = saved::restore(&mut self.ws, &mut self.editors.pending);
        for key in placed {
            self.label_note(&key);
            let line = self
                .editors
                .saved
                .iter()
                .find(|t| t.id == key.window.as_str())
                .map_or(0, |t| t.line);
            if line > 0 {
                self.editors.goto.insert(key, (line + 1, 1));
            }
        }
    }

    /// Aba de editor que mudou de sessão (a dela sumiu): a vista, o
    /// "ir para" e a aba ativa passam para a chave nova.
    fn follow_moved_editors(&mut self) {
        let now: HashMap<WindowId, TabKey> = self
            .ws
            .editors()
            .into_iter()
            .map(|(k, ..)| (k.window.clone(), k))
            .collect();
        rekey(&mut self.editors.views, &now);
        rekey(&mut self.editors.subs, &now);
        rekey(&mut self.editors.goto, &now);
        for slot in [&mut self.active, &mut self.want, &mut self.fallback] {
            if let Some(k) = slot.as_mut()
                && k.is_local()
                && let Some(new) = now.get(&k.window)
            {
                k.clone_from(new);
            }
        }
    }

    /// Abre `path` num editor (na linha/coluna, 1 = a primeira), na sessão
    /// de `origin`, logo depois dela. Sem `origin`: a aba ativa; sem ela, a
    /// primeira aba da casa (a que a janela mostraria); sem nenhuma, cria a
    /// sessão padrão no host local e abre quando ela chegar.
    pub(crate) fn open_editor(
        &mut self,
        path: PathBuf,
        at: Option<(u32, u32)>,
        origin: Option<TabKey>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let origin = origin
            .or_else(|| self.active.clone())
            .or_else(|| self.initial_tab());
        let Some(origin) = origin else {
            self.editors.waiting = Some((path, at));
            // Também é a sessão padrão: a lista que chegar vazia não cria outra.
            self.created_default = true;
            return self.create_session(LOCAL_HOST, crate::connection::NEW_SESSION_LABEL, cx);
        };
        let text = path.to_string_lossy().into_owned();
        if let Some(key) = self.ws.find_editor(&origin.host, &origin.session, &text) {
            if let (Some(view), Some((l, c))) = (self.editors.views.get(&key).cloned(), at) {
                view.update(cx, |v, cx| v.goto(l, c, window, cx));
            } else if let Some(at) = at {
                self.editors.goto.insert(key.clone(), at);
            }
            return self.activate(&key, window, cx);
        }
        let pos = self
            .session_tabs(&origin.host, &origin.session)
            .iter()
            .position(|k| *k == origin)
            .map(|p| p + 1);
        let id = editor_id(self.editors.next);
        self.editors.next += 1;
        let home = std::env::var("HOME").ok();
        let tab = editor_tab(id, &text, home.as_deref());
        let Some(key) = self.ws.add_editor(&origin.host, &origin.session, tab, pos) else {
            return;
        };
        self.label_note(&key);
        if let Some(at) = at {
            self.editors.goto.insert(key.clone(), at);
        }
        self.persist_editors(cx);
        self.activate(&key, window, cx);
    }

    /// Abre o arquivo que esperava uma sessão, se ela já chegou.
    pub(super) fn open_waiting_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.editors.waiting.is_none() || self.initial_tab().is_none() {
            return;
        }
        if let Some((path, at)) = self.editors.waiting.take() {
            self.open_editor(path, at, None, window, cx);
        }
    }

    /// A vista do editor da aba (criada agora, se preciso: lê o arquivo).
    pub(super) fn editor_view(
        &mut self,
        key: &TabKey,
        path: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<EditorTab>> {
        if let Some(v) = self.editors.views.get(key) {
            return Some(v.clone());
        }
        let goto = self.editors.goto.remove(key);
        let remote = key.host != LOCAL_HOST;
        let mono = self.font.family.clone();
        let file = PathBuf::from(path);
        let note = !remote && self.is_note(&file);
        let view = cx.new(|cx| {
            let mut tab = EditorTab::new(file, goto, remote, mono, window, cx);
            if note {
                tab.make_note();
            }
            tab
        });
        // A aba pode mudar de sessão: acha a chave atual pelo ID.
        let id = key.window.clone();
        let sub = cx.subscribe_in(&view, window, move |r, _, e: &TabEvent, window, cx| {
            let Some(k) = r.editors.key_of(&id) else {
                return;
            };
            match e {
                TabEvent::Modified(m) => {
                    if r.ws.set_modified(&k, *m) {
                        cx.notify();
                    }
                }
                TabEvent::Close => r.remove_editor(&k, window, cx),
                TabEvent::Title(title) => {
                    if r.ws.set_label(&k, title) {
                        cx.notify();
                    }
                }
            }
        });
        self.editors.subs.insert(key.clone(), sub);
        self.editors.views.insert(key.clone(), view.clone());
        self.sync_config_notice(cx);
        Some(view)
    }

    /// Fechar a aba de editor: com mudança não salva, a aba pergunta.
    pub(super) fn close_editor(&mut self, key: &TabKey, cx: &mut Context<Self>) {
        match self.editors.views.get(key).cloned() {
            Some(v) if v.read(cx).is_modified() => {
                self.want = Some(key.clone());
                v.update(cx, EditorTab::request_close);
            }
            _ => {
                if self.active.as_ref() == Some(key) {
                    self.fallback = self.neighbor(key);
                }
                self.drop_editor(key, cx);
            }
        }
    }

    fn remove_editor(&mut self, key: &TabKey, window: &mut Window, cx: &mut Context<Self>) {
        if self.active.as_ref() == Some(key) {
            self.fallback = self.neighbor(key);
        }
        self.drop_editor(key, cx);
        if let Some(k) = self.want.take() {
            self.activate(&k, window, cx);
        }
    }

    pub(super) fn drop_editor(&mut self, key: &TabKey, cx: &mut Context<Self>) {
        self.ws.remove_local(key);
        self.editors.views.remove(key);
        self.editors.subs.remove(key);
        self.editors.goto.remove(key);
        self.persist_editors(cx);
        self.model_changed(cx);
    }

    /// Aba com o `config.toml` aberto: os problemas do `[keybindings]`
    /// (tecla inválida, ação desconhecida, conflito) e TOML quebrado
    /// aparecem como aviso nela; resolvidos, o aviso some.
    pub(super) fn sync_config_notice(&self, cx: &mut Context<Self>) {
        let store = self.live.read(cx).store();
        let Some(file) = store.paths().map(exodus_core::config::Paths::config_file) else {
            return;
        };
        let notice = file_notice(store.issues(), store.warnings()).map(SharedString::from);
        let same = |p: &Path| same_file(p, &file);
        let views: Vec<Entity<EditorTab>> = self
            .editors
            .views
            .values()
            .filter(|v| same(v.read(cx).path()))
            .cloned()
            .collect();
        for view in views {
            view.update(cx, |t, cx| t.set_config_notice(notice.clone(), cx));
        }
    }

    /// Grava a lista das abas (com a linha do cursor de cada uma).
    pub(super) fn persist_editors(&mut self, cx: &mut Context<Self>) {
        let Some(file) = self.editors.file.clone() else {
            return;
        };
        let views = &self.editors.views;
        let line = |k: &TabKey| views.get(k).and_then(|v| v.read(cx).cursor_line(cx));
        let mut pending = self.editors.pending.clone();
        pending.extend(saved::stranded(&self.ws, &self.editors.saved));
        let list = saved::snapshot(&self.ws, &pending, line, &self.editors.saved);
        if list == self.editors.saved {
            return;
        }
        if let Err(e) = saved::save(&file, &list) {
            tracing::warn!(error = %e, "lista das abas de editor não gravou");
        }
        self.editors.saved = list;
    }
}

/// O mesmo arquivo (links e `..` resolvidos quando ele existe).
fn same_file(a: &Path, b: &Path) -> bool {
    a == b
        || matches!(
            (std::fs::canonicalize(a), std::fs::canonicalize(b)),
            (Ok(x), Ok(y)) if x == y
        )
}

/// Troca as chaves de `map` cuja aba mudou de sessão (mesmo ID).
fn rekey<V>(map: &mut HashMap<TabKey, V>, now: &HashMap<WindowId, TabKey>) {
    let moved: Vec<TabKey> = map
        .keys()
        .filter(|k| now.get(&k.window).is_some_and(|n| n != *k))
        .cloned()
        .collect();
    for old in moved {
        if let (Some(v), Some(new)) = (map.remove(&old), now.get(&old.window)) {
            map.insert(new.clone(), v);
        }
    }
}

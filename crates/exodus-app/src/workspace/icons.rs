//! Ícone da aba: cola entre o modelo e a `exodus_core::detect`.
//!
//! A detecção é síncrona e pede as pastas a um `DirLister`; aqui o lister
//! lê um cache de listagens que chegam por `terminal.list_dir` (rede,
//! assíncrono). Pasta que falta no cache vira um pedido
//! ([`super::Effect::ListDir`]) e, quando a resposta chega, a aba é
//! detectada de novo. Sem polling: só eventos e a abertura da aba.
//!
//! [`glyph`] é o ponto de troca do desenho: hoje uma sigla sobre a cor da
//! marca; os SVGs do Simple Icons entram aqui depois.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use exodus_core::detect::{
    DetectInput, Detection, Detector, DirItem, DirLister, ForegroundProcess,
};
use exodus_proto::control::terminal::DirListing;
use exodus_proto::event::block::ProcessInfo;

use super::Tab;

/// Detector + listagens recebidas + pedidos em andamento.
#[derive(Debug, Default)]
pub(super) struct IconState {
    detector: Detector,
    listings: HashMap<(String, String), Vec<DirItem>>,
    requested: HashSet<(String, String)>,
    /// Listagens velhas: ainda servem (sem piscar o ícone), mas pedem outra.
    stale: HashSet<(String, String)>,
}

/// Lê o cache e anota a pasta que faltou (ou está velha).
struct CacheLister<'a> {
    host: &'a str,
    listings: &'a HashMap<(String, String), Vec<DirItem>>,
    stale: &'a HashSet<(String, String)>,
    missing: RefCell<Option<String>>,
}

impl DirLister for CacheLister<'_> {
    fn list(&self, path: &str) -> Option<Vec<DirItem>> {
        let key = (self.host.to_owned(), path.to_owned());
        let hit = self.listings.get(&key);
        if hit.is_none() || self.stale.contains(&key) {
            *self.missing.borrow_mut() = Some(path.to_owned());
        }
        hit.cloned()
    }
}

impl IconState {
    /// Detecta o ícone da aba; devolve também a pasta a listar, se faltou
    /// (e ainda não foi pedida).
    pub(super) fn detect(&mut self, host: &str, tab: &Tab) -> (Detection, Option<String>) {
        let input = DetectInput {
            host: host.to_owned(),
            process: tab.process.clone(),
            app: tab.app.clone(),
            cwd: tab.cwd.clone(),
            home: tab.home.clone(),
        };
        let lister = CacheLister {
            host,
            listings: &self.listings,
            stale: &self.stale,
            missing: RefCell::new(None),
        };
        let detection = self.detector.detect(&input, &lister);
        let missing = lister.missing.into_inner();
        let wanted = missing.filter(|p| self.requested.insert((host.to_owned(), p.clone())));
        (detection, wanted)
    }

    /// Guarda a listagem de `path`; `None` (falhou) não fica no cache e
    /// a pasta pode ser pedida de novo no próximo evento da aba.
    pub(super) fn store(&mut self, host: &str, path: &str, items: Option<Vec<DirItem>>) {
        let key = (host.to_owned(), path.to_owned());
        self.requested.remove(&key);
        if let Some(items) = items {
            self.detector.invalidate(host, path);
            self.stale.remove(&key);
            self.listings.insert(key, items);
        }
    }

    /// Marca a listagem de `path` como velha (o processo ou a pasta da aba
    /// mudou: um comando pode ter criado o arquivo que dá o ícone). Ela
    /// continua valendo até a nova chegar.
    pub(super) fn invalidate(&mut self, host: &str, path: &str) {
        let key = (host.to_owned(), path.to_owned());
        if self.listings.contains_key(&key) {
            // O detector também guarda o resultado da pasta.
            self.detector.invalidate(host, path);
            self.stale.insert(key);
        }
    }

    /// O pedido de `path` não saiu (sem conexão): pode pedir de novo.
    pub(super) fn dropped(&mut self, host: &str, path: &str) {
        self.requested.remove(&(host.to_owned(), path.to_owned()));
    }
}

/// Itens de um `terminal.list_dir` (`status` diferente de `ok` = `None`).
#[must_use]
pub fn dir_items(listing: &DirListing) -> Option<Vec<DirItem>> {
    if listing.status != "ok" {
        return None;
    }
    let items = listing
        .entries
        .iter()
        .map(|e| {
            if e.file {
                DirItem::file(&e.name)
            } else {
                DirItem::dir(&e.name)
            }
        })
        .collect();
    Some(items)
}

/// Processo do Rex → entrada da detecção.
#[must_use]
pub fn foreground(p: &ProcessInfo) -> ForegroundProcess {
    ForegroundProcess {
        name: p.name.clone(),
        argv0: p.argv0.clone(),
        script: p.script.clone(),
        argv: p.argv0.iter().cloned().collect(),
        cwd: p.cwd.clone(),
        pid: Some(p.pid),
    }
}

/// A pasta da aba do host `host`: `file://host/caminho` (OSC 7) vira
/// `/caminho`, caminho puro fica igual. No host local, um OSC 7 com o nome de
/// outra máquina (um `ssh` dentro da aba, ou a saída de um programa) não
/// vale: a pasta é de lá, e seguir ela aqui apontaria o Git e os Arquivos
/// para uma pasta que ninguém escolheu. `None` = fica a do processo.
#[must_use]
pub fn tab_pwd(host: &str, pwd: &str) -> Option<String> {
    let (from, path) = split_pwd(pwd);
    let foreign = host == crate::app::LOCAL_HOST && !from.is_none_or(is_this_machine);
    (!foreign).then_some(path)
}

/// O host (`None` sem `file://`) e o caminho de um OSC 7.
fn split_pwd(pwd: &str) -> (Option<&str>, String) {
    let Some(rest) = pwd.strip_prefix("file://") else {
        return (None, pwd.to_owned());
    };
    let (host, path) = rest.find('/').map_or((rest, "/"), |i| rest.split_at(i));
    (Some(host), percent_decode(path))
}

/// `host` (de um OSC 7) é esta máquina: vazio, `localhost` ou o nome
/// dela, sem diferenciar maiúsculas nem o domínio.
fn is_this_machine(host: &str) -> bool {
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let name = NAME
        .get_or_init(|| std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default());
    same_machine(host, name)
}

fn same_machine(host: &str, name: &str) -> bool {
    let short = |h: &str| {
        h.trim()
            .split('.')
            .next()
            .unwrap_or_default()
            .to_lowercase()
    };
    let host = short(host);
    host.is_empty() || host == "localhost" || host == short(name)
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok());
        match (bytes[i], hex.and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(b)) => {
                out.push(b);
                i += 3;
            }
            (b, _) => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Id do terminal genérico na `exodus_core::detect`.
const TERMINAL: &str = "terminal";

/// Siglas conhecidas; o resto usa as duas primeiras letras do nome.
const GLYPHS: &[(&str, &str)] = &[
    ("agent.claude", "✻"),
    ("agent.codex", "Cx"),
    ("agent.gemini", "✦"),
    ("agent.antigravity", "A"),
    ("lang.node", "JS"),
    ("lang.python", "Py"),
    ("lang.rust", "Rs"),
    ("lang.go", "Go"),
    ("lang.dotnet", ".N"),
    ("lang.cpp", "C+"),
    ("lang.javascript", "JS"),
    ("lang.typescript", "TS"),
    ("lang.bash", "$_"),
    ("file.json", "{}"),
    ("file.yaml", "Y"),
    ("file.toml", "T"),
    ("file.markdown", "M↓"),
    ("file.html", "<>"),
    ("file.css", "#"),
    ("file.sql", "Sq"),
    ("file.text", "≡"),
    ("fw.nextjs", "N"),
    ("fw.vite", "V"),
    ("tool.docker", "Dk"),
    ("tool.neovim", "Nv"),
    ("tool.vim", "Vi"),
    ("tool.ssh", "ss"),
    ("tool.postgres", "Pg"),
];

/// O desenho do ícone: texto curto, cor do texto e cor do fundo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Glyph {
    /// Sigla ou símbolo.
    pub text: String,
    /// Cor do texto (`0xRRGGBB`).
    pub fg: u32,
    /// Cor da marca (`0xRRGGBB`).
    pub bg: u32,
}

/// Desenho do ícone `icon` com a cor `color` (de [`Detection`]).
#[must_use]
pub fn glyph(icon: &str, color: u32) -> Glyph {
    if icon == TERMINAL {
        // `>_` verde sobre cinza escuro (DESIGN.md).
        return Glyph {
            text: ">_".into(),
            fg: 0x4ADE80,
            bg: color,
        };
    }
    let text = GLYPHS
        .iter()
        .find(|(id, _)| *id == icon)
        .map_or_else(|| initials(icon), |(_, g)| (*g).to_owned());
    let fg = if luminance(color) > 0.55 {
        0x1A1A1A
    } else {
        0xFFFFFF
    };
    Glyph {
        text,
        fg,
        bg: color,
    }
}

/// Fundo neutro claro (no modo escuro) para marca quase preta ou branca.
const NEUTRAL_LIGHT: u32 = 0xE4E4E7;
/// Fundo neutro escuro (no modo claro) para marca quase preta ou branca.
const NEUTRAL_DARK: u32 = 0x3F3F46;

/// Cor do fundo do ícone no modo atual. Marca quase preta (Rust, Vercel,
/// GitHub) ou quase branca some no fundo da janela, então vira um tom
/// neutro de contraste: claro no escuro, escuro no claro. O `>_` do
/// terminal genérico fica no cinza dele (DESIGN.md).
#[must_use]
pub fn badge_color(icon: &str, color: u32, light: bool) -> u32 {
    let lum = luminance(color);
    if icon == TERMINAL || (0.012..=0.85).contains(&lum) {
        color
    } else if light {
        NEUTRAL_DARK
    } else {
        NEUTRAL_LIGHT
    }
}

fn initials(icon: &str) -> String {
    let name = icon.rsplit('.').next().unwrap_or(icon);
    let mut chars = name.chars();
    let first = chars.next().map(|c| c.to_ascii_uppercase());
    first.into_iter().chain(chars.next()).collect()
}

/// Luminância relativa (WCAG) de `0xRRGGBB`.
#[must_use]
pub fn luminance(rgb: u32) -> f32 {
    let channel = |shift: u32| {
        let c = ((rgb >> shift) & 0xFF) as f32 / 255.0;
        if c <= 0.039_28 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
}

#[cfg(test)]
mod pwd_tests {
    use super::*;

    #[test]
    fn osc7_de_outra_maquina_nao_vale_no_host_local() {
        let local = crate::app::LOCAL_HOST;
        assert_eq!(tab_pwd(local, "/a/b").as_deref(), Some("/a/b"));
        assert_eq!(tab_pwd(local, "file:///a%20b").as_deref(), Some("/a b"));
        assert_eq!(tab_pwd(local, "file://localhost/a").as_deref(), Some("/a"));
        assert_eq!(tab_pwd(local, "file://outra.maquina.invalid/a"), None);
        // Host remoto: a pasta é de lá mesmo.
        let remote = tab_pwd("host:1", "file://outra.maquina.invalid/a");
        assert_eq!(remote.as_deref(), Some("/a"));
    }

    #[test]
    fn nome_da_maquina_sem_maiusculas_nem_dominio() {
        assert!(same_machine("", "pc\n"));
        assert!(same_machine("PC.lan", "pc\n"));
        assert!(same_machine("pc", "pc.exemplo.dev"));
        assert!(!same_machine("servidor", "pc\n"));
    }
}

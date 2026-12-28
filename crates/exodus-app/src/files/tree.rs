//! A árvore de arquivos da pasta, sem GPUI: o que está aberto, o
//! conteúdo de cada pasta (lido quando abre) e as linhas visíveis em
//! ordem, pastas antes de arquivos. Também a busca por nome.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Pastas que a árvore não mostra.
const HIDDEN: &[&str] = &[".git"];
/// Pastas que a busca fora de um repositório não varre (pesadas e
/// geradas; num repositório quem decide é o `.gitignore`).
const HEAVY: &[&str] = &[".git", "node_modules", "target", ".venv", "dist", "build"];
/// Arquivos que a busca considera, no máximo (pasta gigante não trava).
const MAX_CANDIDATES: usize = 200_000;
/// Resultados da busca mostrados.
pub const MAX_HITS: usize = 200;

/// Um arquivo ou pasta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    /// Nome (sem a pasta).
    pub name: String,
    /// Caminho completo.
    pub path: PathBuf,
    /// É pasta?
    pub dir: bool,
    /// Tamanho e data (colunas da lista larga).
    pub meta: super::columns::Meta,
}

/// Uma linha visível da árvore.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// O arquivo ou pasta.
    pub node: Node,
    /// Profundidade (0 = direto na raiz).
    pub depth: usize,
    /// Pasta aberta?
    pub open: bool,
}

/// O conteúdo de `dir`: pastas antes, depois arquivos, por nome sem
/// diferenciar maiúsculas. Sem `.git`.
pub fn read_dir(dir: &Path) -> std::io::Result<Vec<Node>> {
    let mut nodes: Vec<Node> = std::fs::read_dir(dir)?
        .filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if HIDDEN.contains(&name.as_str()) {
                return None;
            }
            // Link para pasta conta como pasta (segue o link, como o VS Code).
            let meta = std::fs::metadata(e.path()).ok();
            let dir = meta.as_ref().is_some_and(std::fs::Metadata::is_dir);
            Some(Node {
                name,
                path: e.path(),
                dir,
                meta: meta
                    .map(|m| super::columns::Meta::from_fs(&m))
                    .unwrap_or_default(),
            })
        })
        .collect();
    nodes.sort_by(|a, b| {
        b.dir
            .cmp(&a.dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(nodes)
}

/// A árvore de uma pasta.
#[derive(Debug, Default)]
pub struct Tree {
    root: PathBuf,
    open: HashSet<PathBuf>,
    cache: HashMap<PathBuf, Vec<Node>>,
}

impl Tree {
    /// Árvore de `root`, com só a raiz lida.
    #[must_use]
    pub fn new(root: PathBuf) -> Self {
        let mut tree = Self {
            root,
            ..Self::default()
        };
        tree.load(&tree.root.clone());
        tree
    }

    /// A pasta da árvore.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    fn load(&mut self, dir: &Path) {
        match read_dir(dir) {
            Ok(nodes) => {
                self.cache.insert(dir.to_path_buf(), nodes);
            }
            Err(e) => {
                tracing::debug!(error = %e, dir = %dir.display(), "pasta não lida");
                self.cache.insert(dir.to_path_buf(), Vec::new());
            }
        }
    }

    /// Abre ou fecha a pasta `dir` (lê o conteúdo na primeira vez).
    pub fn toggle(&mut self, dir: &Path) {
        if !self.open.remove(dir) {
            if !self.cache.contains_key(dir) {
                self.load(dir);
            }
            self.open.insert(dir.to_path_buf());
        }
    }

    /// Abre as pastas entre a raiz e `path` (o arquivo aparece na
    /// árvore). Fora da raiz, nada. Devolve se abriu alguma.
    pub fn reveal(&mut self, path: &Path) -> bool {
        let Ok(rel) = path.strip_prefix(&self.root) else {
            return false;
        };
        let mut dir = self.root.clone();
        let mut opened = false;
        let parents: Vec<_> = rel
            .parent()
            .into_iter()
            .flat_map(Path::components)
            .collect();
        for part in parents {
            dir.push(part);
            if !self.open.contains(&dir) {
                if !self.cache.contains_key(&dir) {
                    self.load(&dir);
                }
                self.open.insert(dir.clone());
                opened = true;
            }
        }
        opened
    }

    /// Relê a raiz e as pastas abertas (o disco mudou); pastas que
    /// sumiram fecham.
    pub fn refresh(&mut self) {
        self.open.retain(|d| d.is_dir());
        self.cache.clear();
        let dirs: Vec<PathBuf> = std::iter::once(self.root.clone())
            .chain(self.open.iter().cloned())
            .collect();
        for d in dirs {
            self.load(&d);
        }
    }

    /// A raiz e as pastas abertas (o que a aba vigia).
    pub fn shown_dirs(&self) -> impl Iterator<Item = &Path> {
        std::iter::once(self.root.as_path()).chain(self.open.iter().map(PathBuf::as_path))
    }

    /// As linhas visíveis, em ordem.
    #[must_use]
    pub fn rows(&self) -> Vec<Row> {
        let mut out = Vec::new();
        self.push_rows(&self.root, 0, &mut out);
        out
    }

    fn push_rows(&self, dir: &Path, depth: usize, out: &mut Vec<Row>) {
        for node in self.cache.get(dir).into_iter().flatten() {
            let open = node.dir && self.open.contains(&node.path);
            out.push(Row {
                node: node.clone(),
                depth,
                open,
            });
            if open {
                self.push_rows(&node.path, depth + 1, out);
            }
        }
    }
}

/// Arquivos de `root` para buscar (caminhos relativos): os do git
/// (respeita o `.gitignore`) num repositório; senão, uma varredura que
/// pula pastas pesadas.
#[must_use]
pub fn candidates(root: &Path) -> Vec<String> {
    git_files(root).unwrap_or_else(|| {
        let mut out = Vec::new();
        walk(root, root, &mut out);
        out
    })
}

fn git_files(root: &Path) -> Option<Vec<String>> {
    let out = Command::new("git") // no-i18n: programa
        // Sem `core.fsmonitor`: é um comando que o git rodaria sozinho.
        .args(["-c", "core.fsmonitor=false", "-C"])
        .arg(root)
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    Some(
        text.split('\0')
            .filter(|s| !s.is_empty())
            .take(MAX_CANDIDATES)
            .map(str::to_owned)
            .collect(),
    )
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.filter_map(Result::ok) {
        if out.len() >= MAX_CANDIDATES {
            return;
        }
        let name = e.file_name();
        let Ok(kind) = e.file_type() else { continue };
        if kind.is_dir() {
            if !HEAVY.contains(&name.to_string_lossy().as_ref()) {
                walk(root, &e.path(), out);
            }
        } else if let Ok(rel) = e.path().strip_prefix(root) {
            out.push(rel.to_string_lossy().into_owned());
        }
    }
}

/// Os caminhos (relativos) que batem com `query`, os melhores antes: o
/// nome começa com a busca, o nome contém, o caminho contém e, por fim,
/// as letras da busca em ordem no caminho. Sem diferenciar maiúsculas;
/// empate, o caminho mais curto.
#[must_use]
pub fn search(files: &[String], query: &str) -> Vec<String> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let mut hits: Vec<(u8, usize, &String)> = files
        .iter()
        .filter_map(|f| score(f, &q).map(|s| (s, f.len(), f)))
        .collect();
    hits.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(b.2)));
    hits.into_iter()
        .take(MAX_HITS)
        .map(|(_, _, f)| f.clone())
        .collect()
}

fn score(path: &str, q: &str) -> Option<u8> {
    let lower = path.to_lowercase();
    let name = lower.rsplit('/').next().unwrap_or(&lower);
    if name.starts_with(q) {
        Some(0)
    } else if name.contains(q) {
        Some(1)
    } else if lower.contains(q) {
        Some(2)
    } else if in_order(&lower, q) {
        Some(3)
    } else {
        None
    }
}

/// As letras de `q` aparecem em `s` nessa ordem (com outras no meio)?
fn in_order(s: &str, q: &str) -> bool {
    let mut it = s.chars();
    q.chars().all(|c| c == ' ' || it.any(|x| x == c))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("exodus-files-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("src/deep")).unwrap();
        std::fs::create_dir_all(d.join(".git")).unwrap();
        std::fs::create_dir_all(d.join("Zeta")).unwrap();
        for f in ["b.txt", "A.md", "src/main.rs", "src/deep/x.rs"] {
            std::fs::write(d.join(f), "").unwrap();
        }
        d
    }

    fn names(rows: &[Row]) -> Vec<(usize, &str)> {
        rows.iter()
            .map(|r| (r.depth, r.node.name.as_str()))
            .collect()
    }

    #[test]
    fn pastas_antes_sem_git_e_abre_dentro() {
        let d = tmp("tree");
        let mut tree = Tree::new(d.clone());
        let rows = tree.rows();
        assert_eq!(
            names(&rows),
            [(0, "src"), (0, "Zeta"), (0, "A.md"), (0, "b.txt")]
        );
        tree.toggle(&d.join("src"));
        assert_eq!(
            names(&tree.rows()),
            [
                (0, "src"),
                (1, "deep"),
                (1, "main.rs"),
                (0, "Zeta"),
                (0, "A.md"),
                (0, "b.txt")
            ]
        );
        tree.toggle(&d.join("src"));
        assert_eq!(tree.rows().len(), 4);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn reveal_abre_as_pastas_ate_o_arquivo() {
        let d = tmp("reveal");
        let mut tree = Tree::new(d.clone());
        assert!(tree.reveal(&d.join("src/deep/x.rs")));
        let rows = tree.rows();
        assert!(rows.iter().any(|r| r.node.name == "x.rs" && r.depth == 2));
        assert!(!tree.reveal(&d.join("src/deep/x.rs")));
        assert!(!tree.reveal(Path::new("/fora/daqui.rs")));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn refresh_ve_arquivo_novo_e_fecha_pasta_apagada() {
        let d = tmp("refresh");
        let mut tree = Tree::new(d.clone());
        tree.toggle(&d.join("Zeta"));
        std::fs::write(d.join("novo.txt"), "").unwrap();
        std::fs::remove_dir_all(d.join("Zeta")).unwrap();
        tree.refresh();
        let rows = tree.rows();
        assert!(rows.iter().any(|r| r.node.name == "novo.txt"));
        assert!(rows.iter().all(|r| r.node.name != "Zeta"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn varredura_fora_do_git_pula_pastas_pesadas() {
        let d = tmp("walk");
        std::fs::create_dir_all(d.join("node_modules/pkg")).unwrap();
        std::fs::write(d.join("node_modules/pkg/index.js"), "").unwrap();
        let mut out = Vec::new();
        walk(&d, &d, &mut out);
        out.sort();
        assert_eq!(out, ["A.md", "b.txt", "src/deep/x.rs", "src/main.rs"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn busca_poe_o_nome_antes_do_caminho() {
        let files: Vec<String> = [
            "docs/main-notes.md",
            "src/main.rs",
            "main/readme.md",
            "crates/app/src/mod.rs",
        ]
        .map(String::from)
        .to_vec();
        assert_eq!(
            search(&files, "main"),
            ["src/main.rs", "docs/main-notes.md", "main/readme.md"]
        );
        assert_eq!(search(&files, "camr"), ["crates/app/src/mod.rs"]);
        assert!(search(&files, "  ").is_empty());
        assert_eq!(search(&files, "MAIN.RS"), ["src/main.rs"]);
    }
}

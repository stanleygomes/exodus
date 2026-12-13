//! A lista de branches com busca, sem GPUI: locais primeiro (a atual no
//! topo), depois as remotas que ainda não têm local com o mesmo nome.

use exodus_core::git::Branch;

/// As branches que casam com `query` (sem diferença de maiúsculas; as
/// letras na ordem, como na busca rápida), na ordem da tela.
#[must_use]
pub fn filter<'a>(list: &'a [Branch], query: &str) -> Vec<&'a Branch> {
    let q = query.trim().to_lowercase();
    let local = |name: &str| list.iter().any(|b| !b.is_remote && b.name == name);
    let mut out: Vec<&Branch> = list
        .iter()
        .filter(|b| !b.is_remote || !local(short(&b.name)))
        .filter(|b| matches(&b.name.to_lowercase(), &q))
        .collect();
    out.sort_by_key(|b| (!b.is_current, b.is_remote));
    out
}

/// `origin/feat/x` → `feat/x`.
#[must_use]
pub fn short(remote: &str) -> &str {
    remote.split_once('/').map_or(remote, |(_, rest)| rest)
}

/// As letras de `q` aparecem em `name` nessa ordem.
fn matches(name: &str, q: &str) -> bool {
    let mut chars = name.chars();
    q.chars().all(|c| chars.any(|n| n == c))
}

/// Nome que o git aceita (o git confere de novo; isto evita o óbvio).
#[must_use]
pub fn valid_name(name: &str) -> bool {
    let bad_char = |c: char| c.is_whitespace() || "~^:?*[\\".contains(c);
    !name.is_empty()
        && !name.starts_with('-')
        && !name.starts_with('/')
        && !name.ends_with('/')
        && !name.ends_with(".lock")
        && !name.ends_with('.')
        && !name.contains("..")
        && !name.contains("@{")
        && !name.chars().any(bad_char)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn branch(name: &str, remote: bool, current: bool) -> Branch {
        Branch {
            name: name.into(),
            is_remote: remote,
            is_current: current,
            hash: String::new(),
            upstream: None,
            ahead: 0,
            behind: 0,
        }
    }

    #[test]
    fn atual_no_topo_e_remota_duplicada_some() {
        let list = vec![
            branch("feat/a", false, false),
            branch("main", false, true),
            branch("origin/main", true, false),
            branch("origin/feat/b", true, false),
        ];
        let names: Vec<&str> = filter(&list, "").iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["main", "feat/a", "origin/feat/b"]);
        let names: Vec<&str> = filter(&list, "fb")
            .iter()
            .map(|b| b.name.as_str())
            .collect();
        assert_eq!(names, ["origin/feat/b"]);
    }

    #[test]
    fn nomes_validos() {
        assert!(valid_name("feat/git-panel"));
        for bad in ["", "-x", "a b", "a..b", "x.lock", "a~1", "x/"] {
            assert!(!valid_name(bad), "{bad}");
        }
    }
}

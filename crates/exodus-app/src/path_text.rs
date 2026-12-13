//! Caminhos para mostrar na tela: `~` no lugar do home e o meio trocado
//! por `…`, guardando o fim (o nome do arquivo ou da pasta é o que diz
//! onde se está). Regra única para lateral, editor, Git, busca e
//! diálogos.

/// `path` com o home (`home`) virando `~` e, se tiver mais partes que
/// `keep` depois da raiz, o meio virando `…` (`~/…/src/main.rs`).
#[must_use]
pub fn shorten(path: &str, home: Option<&str>, keep: usize) -> String {
    let tilde = tilde(path, home);
    let rooted = tilde.starts_with('/');
    let parts: Vec<&str> = tilde.split('/').filter(|p| !p.is_empty()).collect();
    let Some((first, rest)) = parts.split_first() else {
        return tilde;
    };
    if keep == 0 || rest.len() <= keep {
        return tilde;
    }
    let head = if rooted {
        format!("/{first}")
    } else {
        (*first).to_owned()
    };
    let tail = rest[rest.len() - keep..].join("/");
    format!("{head}/…/{tail}")
}

/// [`shorten`] com o `$HOME` desta máquina.
#[must_use]
pub fn shorten_local(path: &str, keep: usize) -> String {
    let home = std::env::var("HOME").ok();
    shorten(path, home.as_deref(), keep)
}

/// Troca o começo `home` por `~` (só em fronteira de pasta).
fn tilde(path: &str, home: Option<&str>) -> String {
    let Some(home) = home
        .map(|h| h.trim_end_matches('/'))
        .filter(|h| !h.is_empty())
    else {
        return path.to_owned();
    };
    match path.strip_prefix(home) {
        Some("") => "~".to_owned(),
        Some(rest) if rest.starts_with('/') => format!("~{rest}"),
        _ => path.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::shorten;

    #[test]
    fn home_vira_til_e_o_meio_vira_reticencias() {
        let h = Some("/home/u");
        assert_eq!(
            shorten("/home/u/projects/exodus-demo", h, 1),
            "~/…/exodus-demo"
        );
        assert_eq!(shorten("/home/u/projects", h, 1), "~/projects");
        assert_eq!(shorten("/home/u", h, 1), "~");
        assert_eq!(shorten("/home/user2", h, 1), "/home/user2");
        assert_eq!(
            shorten("/home/u/p/demo/src/main.rs", h, 2),
            "~/…/src/main.rs"
        );
        assert_eq!(shorten("/tmp/a/b/c", None, 1), "/tmp/…/c");
        assert_eq!(shorten("/tmp/c", None, 1), "/tmp/c");
        assert_eq!(shorten("/srv", None, 1), "/srv");
        assert_eq!(
            shorten("~/projects/exodus-demo", None, 1),
            "~/…/exodus-demo"
        );
        assert_eq!(shorten("", None, 1), "");
    }
}

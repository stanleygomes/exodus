//! File name rules for notes.

use super::NoteError;

/// Longest note file stem, in bytes (file systems cap names at 255).
const MAX_STEM: usize = 100;

/// Turns a free-form title into a safe file stem.
///
/// Path separators and control characters become `-`; leading dots are
/// dropped (hidden names such as `.trash` are reserved). Fails if nothing
/// usable is left.
pub(super) fn sanitize(title: &str) -> Result<String, NoteError> {
    let cleaned: String = title
        .chars()
        .map(|c| {
            if c == '/' || c == '\\' || c.is_control() {
                '-'
            } else {
                c
            }
        })
        .collect();
    let mut stem = cleaned.trim().trim_start_matches('.').trim().to_owned();
    while stem.len() > MAX_STEM {
        stem.pop();
    }
    let stem = stem.trim_end().to_owned();
    if stem.is_empty() {
        return Err(NoteError::InvalidName(title.to_owned()));
    }
    Ok(stem)
}

/// Checks that an id (file stem) is already safe, without rewriting it.
pub(super) fn validate_id(id: &str) -> Result<(), NoteError> {
    match sanitize(id) {
        Ok(clean) if clean == id => Ok(()),
        _ => Err(NoteError::InvalidName(id.to_owned())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_replaces_separators_and_hidden_dots() {
        assert_eq!(sanitize(" a/b\\c ").ok().as_deref(), Some("a-b-c"));
        assert_eq!(sanitize("..x").ok().as_deref(), Some("x"));
        assert!(sanitize("..").is_err());
        assert!(sanitize("   ").is_err());
    }

    #[test]
    fn validate_rejects_traversal() {
        assert!(validate_id("../x").is_err());
        assert!(validate_id(".trash").is_err());
        assert!(validate_id("ok note").is_ok());
    }
}

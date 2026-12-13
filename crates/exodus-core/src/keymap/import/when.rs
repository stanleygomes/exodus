//! The `when` clause of a VS Code binding turned into an Exodus context.
//! Only `a && b` chains are understood; each term is a focus (editor or
//! terminal) or a refinement that cannot happen in Exodus and is dropped.
//! Anything else has no equivalent and the binding is skipped.

use super::SkipReason;

/// Where a binding acts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Context {
    /// Everywhere (no `when`).
    Global,
    /// While a file editor has the focus (`editorTextFocus`).
    Editor,
    /// While a terminal has the focus (`terminalFocus`).
    Terminal,
}

const EDITOR: [&str; 3] = ["editorTextFocus", "editorFocus", "textInputFocus"];
const TERMINAL: [&str; 2] = ["terminalFocus", "terminalFocusInAny"];

/// Terms that only narrow the binding to states Exodus does not have (a
/// suggestion popup, a read-only editor...), so dropping them is harmless.
const DROPPED: [&str; 12] = [
    "!editorReadonly",
    "!editorReadOnly",
    "!suggestWidgetVisible",
    "!findWidgetVisible",
    "!inDebugRepl",
    "!isInDiffEditor",
    "!terminalFocus",
    "!editorTextFocus",
    "terminalTextSelected",
    "terminalHasBeenCreated",
    "terminalProcessSupported",
    "!inSnippetMode",
];

/// The context of `when` (`None` or blank = global).
pub(super) fn context(when: Option<&str>) -> Result<Context, SkipReason> {
    let Some(when) = when.map(str::trim).filter(|w| !w.is_empty()) else {
        return Ok(Context::Global);
    };
    let unsupported = || SkipReason::UnsupportedWhen(when.to_owned());
    if when.contains("||") || when.contains('(') {
        return Err(unsupported());
    }
    let (mut editor, mut terminal) = (false, false);
    for term in when
        .split("&&")
        .map(|t| t.split_whitespace().collect::<String>())
    {
        if EDITOR.contains(&term.as_str()) {
            editor = true;
        } else if TERMINAL.contains(&term.as_str()) {
            terminal = true;
        } else if !DROPPED.contains(&term.as_str()) {
            return Err(unsupported());
        }
    }
    match (editor, terminal) {
        (true, false) => Ok(Context::Editor),
        (false, true) => Ok(Context::Terminal),
        _ => Err(unsupported()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focus_terms_become_contexts() {
        assert_eq!(context(None), Ok(Context::Global));
        assert_eq!(context(Some("  ")), Ok(Context::Global));
        assert_eq!(context(Some("editorTextFocus")), Ok(Context::Editor));
        assert_eq!(
            context(Some("editorTextFocus && !editorReadonly")),
            Ok(Context::Editor)
        );
        assert_eq!(context(Some("terminalFocus")), Ok(Context::Terminal));
        assert_eq!(
            context(Some("terminalFocus && terminalTextSelected")),
            Ok(Context::Terminal)
        );
    }

    #[test]
    fn other_clauses_have_no_equivalent() {
        for when in [
            "editorHasSelection",
            "editorTextFocus || terminalFocus",
            "editorTextFocus && terminalFocus",
            "resourceLangId == markdown",
            "!terminalFocus",
            "(editorTextFocus)",
            "listFocus && !inputFocus",
        ] {
            assert!(
                matches!(context(Some(when)), Err(SkipReason::UnsupportedWhen(_))),
                "{when}"
            );
        }
    }
}

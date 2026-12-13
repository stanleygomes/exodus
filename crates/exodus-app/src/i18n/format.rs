//! `{name}` placeholders of a catalog text.

use std::fmt::{Display, Write as _};

/// A placeholder name and its value.
pub type Arg<'a> = (&'static str, &'a dyn Display);

/// Replaces each `{name}` of `template` with its value; a placeholder
/// without a value is kept as is (visible, never a crash).
#[must_use]
pub fn fill(template: &str, args: &[Arg<'_>]) -> String {
    let mut out = String::with_capacity(template.len() + 8);
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find('}') else {
            rest = &rest[start..];
            break;
        };
        let name = &after[..end];
        match args.iter().find(|(n, _)| *n == name) {
            Some((_, value)) => {
                let _ = write!(out, "{value}");
            }
            None => {
                out.push('{');
                out.push_str(name);
                out.push('}');
            }
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

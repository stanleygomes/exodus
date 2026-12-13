//! JSONC (the format of VS Code's settings): JSON plus `//` and `/* */`
//! comments and trailing commas. They are removed outside strings, then
//! `serde_json` parses the rest. Line breaks are kept so error positions
//! still match the file.

/// Plain JSON from JSONC text.
pub(super) fn to_json(text: &str) -> String {
    trailing_commas(&strip_comments(text))
}

fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    while let Some(c) = chars.next() {
        if in_string {
            out.push(c);
            match c {
                '\\' => out.extend(chars.next()),
                '"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match (c, chars.peek()) {
            ('"', _) => {
                in_string = true;
                out.push(c);
            }
            ('/', Some('/')) => {
                for c in chars.by_ref() {
                    if c == '\n' {
                        out.push('\n');
                        break;
                    }
                }
            }
            ('/', Some('*')) => {
                chars.next();
                let mut prev = ' ';
                for c in chars.by_ref() {
                    if c == '\n' {
                        out.push('\n');
                    }
                    if prev == '*' && c == '/' {
                        break;
                    }
                    prev = c;
                }
            }
            _ => out.push(c),
        }
    }
    out
}

/// Drop a `,` followed only by blanks and then `]` or `}`. Runs after the
/// comments are gone.
fn trailing_commas(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut in_string = false;
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        i += 1;
        if in_string {
            out.push(c);
            if c == '\\' {
                out.extend(chars.get(i));
                i += 1;
            } else if c == '"' {
                in_string = false;
            }
            continue;
        }
        if c == '"' {
            in_string = true;
        }
        let next = chars[i..].iter().find(|c| !c.is_whitespace());
        if c == ',' && matches!(next, Some(']' | '}')) {
            continue;
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::to_json;

    fn parse(text: &str) -> serde_json::Value {
        serde_json::from_str(&to_json(text)).unwrap()
    }

    #[test]
    fn removes_comments_and_trailing_commas() {
        let text = r#"// Place your key bindings in this file
        [
            /* block
               comment */
            { "key": "ctrl+d", "command": "x", }, // after
            { "key": "ctrl+/", "command": "a//b /* not */", },
        ]"#;
        let value = parse(text);
        assert_eq!(value[0]["key"], "ctrl+d");
        assert_eq!(value[1]["key"], "ctrl+/");
        assert_eq!(value[1]["command"], "a//b /* not */");
    }

    #[test]
    fn keeps_escaped_quotes_and_commas_in_strings() {
        let value = parse(r#"[{"when": "a == '\",]'", "k": ",}"},]"#);
        assert_eq!(value[0]["when"], "a == '\",]'");
        assert_eq!(value[0]["k"], ",}");
    }

    #[test]
    fn keeps_line_numbers() {
        let text = "[\n// one\n/* two\nthree */\n{\"key\": }\n]";
        let err = serde_json::from_str::<serde_json::Value>(&to_json(text)).unwrap_err();
        assert_eq!(err.line(), 5);
    }
}

//! JSON: pretty print, minify and "does this look like JSON". A
//! validating reindenter: strings and numbers are copied as written
//! (`12345678901234567890` stays exact, `\u00e9` stays escaped), objects
//! keep their key order, and the first error comes with line and column.

use super::{ErrorKind, FormatError, Indent};

/// Nesting limit (deeper input is refused, not overflowed).
const MAX_DEPTH: usize = 512;

/// The text formatted with one member per line.
pub fn pretty(text: &str, indent: Indent) -> Result<String, FormatError> {
    run(text, Some(indent))
}

/// The text with no whitespace between tokens.
pub fn minify(text: &str) -> Result<String, FormatError> {
    run(text, None)
}

/// Whether `text` starts like a JSON object or array (cheap check for
/// menus; [`pretty`] still decides).
#[must_use]
pub fn looks_like(text: &str) -> bool {
    let t = text.trim();
    (t.starts_with('{') && t.ends_with('}')) || (t.starts_with('[') && t.ends_with(']'))
}

fn run(text: &str, indent: Option<Indent>) -> Result<String, FormatError> {
    let mut w = Writer {
        text,
        b: text.as_bytes(),
        i: 0,
        out: String::with_capacity(text.len() + text.len() / 4),
        indent,
    };
    w.ws();
    w.value(0)?;
    w.ws();
    if w.i < w.b.len() {
        return Err(w.err(ErrorKind::TrailingText));
    }
    if indent.is_some() {
        w.out.push('\n');
    }
    Ok(w.out)
}

struct Writer<'a> {
    text: &'a str,
    b: &'a [u8],
    i: usize,
    out: String,
    indent: Option<Indent>,
}

impl Writer<'_> {
    fn err(&self, kind: ErrorKind) -> FormatError {
        FormatError::at(self.text, self.i, kind)
    }

    /// The character at the cursor as an error (end of text if none).
    fn unexpected(&self) -> FormatError {
        match self.text.get(self.i..).and_then(|r| r.chars().next()) {
            Some(c) => self.err(ErrorKind::Unexpected(c)),
            None => self.err(ErrorKind::UnexpectedEnd),
        }
    }

    fn ws(&mut self) {
        while let Some(b' ' | b'\t' | b'\n' | b'\r') = self.b.get(self.i) {
            self.i += 1;
        }
    }

    fn newline(&mut self, depth: usize) {
        if let Some(ind) = self.indent {
            self.out.push('\n');
            ind.push(&mut self.out, depth);
        }
    }

    fn value(&mut self, depth: usize) -> Result<(), FormatError> {
        if depth > MAX_DEPTH {
            return Err(self.err(ErrorKind::TooDeep));
        }
        match self.b.get(self.i) {
            Some(b'{') => self.container(depth, b'}'),
            Some(b'[') => self.container(depth, b']'),
            Some(b'"') => self.string(),
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(b't') => self.literal("true"),
            Some(b'f') => self.literal("false"),
            Some(b'n') => self.literal("null"),
            _ => Err(self.unexpected()),
        }
    }

    /// An object (`close` = `}`) or array (`]`).
    fn container(&mut self, depth: usize, close: u8) -> Result<(), FormatError> {
        let object = close == b'}';
        self.out.push(char::from(self.b[self.i]));
        self.i += 1;
        self.ws();
        if self.b.get(self.i) == Some(&close) {
            self.i += 1;
            self.out.push(char::from(close));
            return Ok(());
        }
        loop {
            self.newline(depth + 1);
            if object {
                self.member_key()?;
            }
            self.value(depth + 1)?;
            self.ws();
            match self.b.get(self.i) {
                Some(b',') => {
                    self.i += 1;
                    self.out.push(',');
                    self.ws();
                }
                Some(c) if *c == close => {
                    self.i += 1;
                    self.newline(depth);
                    self.out.push(char::from(close));
                    return Ok(());
                }
                _ => return Err(self.unexpected()),
            }
        }
    }

    /// `"key":` (and the space after the colon when pretty).
    fn member_key(&mut self) -> Result<(), FormatError> {
        if self.b.get(self.i) != Some(&b'"') {
            return Err(self.unexpected());
        }
        self.string()?;
        self.ws();
        if self.b.get(self.i) != Some(&b':') {
            return Err(self.unexpected());
        }
        self.i += 1;
        self.out.push(':');
        if self.indent.is_some() {
            self.out.push(' ');
        }
        self.ws();
        Ok(())
    }

    fn string(&mut self) -> Result<(), FormatError> {
        let start = self.i;
        self.i += 1;
        loop {
            match self.b.get(self.i) {
                None => return Err(FormatError::at(self.text, start, ErrorKind::BadString)),
                Some(b'"') => break,
                Some(b'\\') => {
                    self.i += 1;
                    self.escape()?;
                }
                Some(c) if *c < 0x20 => return Err(self.err(ErrorKind::BadString)),
                Some(_) => self.i += 1,
            }
        }
        self.i += 1;
        self.copy(start);
        Ok(())
    }

    /// After a backslash: one valid escape.
    fn escape(&mut self) -> Result<(), FormatError> {
        match self.b.get(self.i) {
            Some(b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't') => {
                self.i += 1;
                Ok(())
            }
            Some(b'u') => {
                let hex = self.b.get(self.i + 1..self.i + 5);
                if hex.is_some_and(|h| h.iter().all(u8::is_ascii_hexdigit)) {
                    self.i += 5;
                    Ok(())
                } else {
                    Err(self.err(ErrorKind::BadString))
                }
            }
            _ => Err(self.err(ErrorKind::BadString)),
        }
    }

    fn number(&mut self) -> Result<(), FormatError> {
        let start = self.i;
        let digits = |w: &mut Self| {
            let from = w.i;
            while w.b.get(w.i).is_some_and(u8::is_ascii_digit) {
                w.i += 1;
            }
            w.i > from
        };
        if self.b.get(self.i) == Some(&b'-') {
            self.i += 1;
        }
        let lead_zero = self.b.get(self.i) == Some(&b'0');
        let int_start = self.i;
        if !digits(self) || (lead_zero && self.i - int_start > 1) {
            return Err(FormatError::at(self.text, start, ErrorKind::BadNumber));
        }
        if self.b.get(self.i) == Some(&b'.') {
            self.i += 1;
            if !digits(self) {
                return Err(FormatError::at(self.text, start, ErrorKind::BadNumber));
            }
        }
        if let Some(b'e' | b'E') = self.b.get(self.i) {
            self.i += 1;
            if let Some(b'+' | b'-') = self.b.get(self.i) {
                self.i += 1;
            }
            if !digits(self) {
                return Err(FormatError::at(self.text, start, ErrorKind::BadNumber));
            }
        }
        self.copy(start);
        Ok(())
    }

    fn literal(&mut self, word: &str) -> Result<(), FormatError> {
        if self.b.get(self.i..self.i + word.len()) != Some(word.as_bytes()) {
            return Err(self.unexpected());
        }
        self.i += word.len();
        self.out.push_str(word);
        Ok(())
    }

    /// Copies `start..i` as written.
    fn copy(&mut self, start: usize) {
        self.out
            .push_str(self.text.get(start..self.i).unwrap_or_default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TWO: Indent = Indent::Spaces(2);

    #[test]
    fn formata_mantendo_ordem_e_numeros() {
        let got = pretty(
            r#"{"b":12345678901234567890,"a":[1,2.5e-3,{}],"c":"\u00e9"}"#,
            TWO,
        );
        let want = "{\n  \"b\": 12345678901234567890,\n  \"a\": [\n    1,\n    2.5e-3,\n    {}\n  ],\n  \"c\": \"\\u00e9\"\n}\n";
        assert_eq!(got.unwrap(), want);
    }

    #[test]
    fn minifica() {
        let got = minify("{\n  \"a\" : [ 1 , true , null ] ,\n \"b\": \"x y\"\n}");
        assert_eq!(got.unwrap(), r#"{"a":[1,true,null],"b":"x y"}"#);
    }

    #[test]
    fn erro_com_linha_e_coluna() {
        let e = pretty("{\n  \"a\": 1,\n  \"b\" 2\n}", TWO).unwrap_err();
        assert_eq!((e.line, e.col), (3, 7));
        assert_eq!(e.kind, ErrorKind::Unexpected('2'));
    }

    #[test]
    fn recusa_o_que_nao_e_json() {
        for bad in [
            "{\"a\":01}",
            "[1,]",
            "{'a':1}",
            "\"tab\there\"",
            "[1] x",
            "[",
            "-",
            "1.",
        ] {
            assert!(pretty(bad, TWO).is_err(), "{bad}");
        }
        let deep = "[".repeat(600) + &"]".repeat(600);
        assert_eq!(pretty(&deep, TWO).unwrap_err().kind, ErrorKind::TooDeep);
    }

    #[test]
    fn tab_e_cara_de_json() {
        assert_eq!(pretty("[1]", Indent::Tab).unwrap(), "[\n\t1\n]\n");
        assert!(looks_like("  {\"a\": 1}\n"));
        assert!(!looks_like("ok {"));
    }
}

//! Como o texto recua: tab ou N espaços, adivinhado das linhas. Serve à
//! barra de status do editor e às guias de recuo.

/// Como o arquivo recua.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Indent {
    /// Tab.
    Tabs,
    /// N espaços.
    Spaces(usize),
}

/// O recuo mais comum das linhas recuadas: tab, ou o degrau de espaços
/// mais visto entre uma linha e a seguinte (2, 4, 8 ou 3). Sem nenhuma
/// linha recuada, `None`.
#[must_use]
pub fn detect_indent<'a>(lines: impl IntoIterator<Item = &'a str>) -> Option<Indent> {
    let (mut tabs, mut spaced) = (0usize, 0usize);
    let mut steps = [0usize; 9];
    let mut prev = 0usize;
    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        if line.starts_with('\t') {
            tabs += 1;
            continue;
        }
        let n = line.len() - line.trim_start_matches(' ').len();
        if n > 0 {
            spaced += 1;
        }
        let step = n.abs_diff(prev);
        if (1..steps.len()).contains(&step) {
            steps[step] += 1;
        }
        prev = n;
    }
    if tabs == 0 && spaced == 0 {
        return None;
    }
    if tabs > spaced {
        return Some(Indent::Tabs);
    }
    let best = [2, 4, 8, 3]
        .into_iter()
        .max_by_key(|s| steps[*s])
        .filter(|s| steps[*s] > 0)
        .unwrap_or(4);
    Some(Indent::Spaces(best))
}

/// Quantas linhas olhar para adivinhar o recuo.
const SAMPLE: usize = 400;

/// O recuo das primeiras linhas de `buffer`.
#[must_use]
pub fn of_buffer(buffer: &super::buffer::Buffer) -> Option<Indent> {
    let n = buffer.line_count().min(SAMPLE);
    let lines: Vec<String> = (0..n).map(|i| buffer.line(i)).collect();
    detect_indent(lines.iter().map(String::as_str))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adivinha_o_recuo() {
        let rust = "fn a() {\n    if x {\n        y();\n    }\n}\n";
        assert_eq!(detect_indent(rust.lines()), Some(Indent::Spaces(4)));
        let yaml = "a:\n  b:\n    c: 1\n  d: 2\n";
        assert_eq!(detect_indent(yaml.lines()), Some(Indent::Spaces(2)));
        let go = "func a() {\n\tif x {\n\t\ty()\n\t}\n}\n";
        assert_eq!(detect_indent(go.lines()), Some(Indent::Tabs));
        assert_eq!(detect_indent("a\nb\n".lines()), None);
    }
}

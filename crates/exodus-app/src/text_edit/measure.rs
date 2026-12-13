//! Medida do texto para a quebra e o cursor, sem GPUI.
//!
//! Fonte mono (o editor de código, as notas): a largura vem caractere a
//! caractere ([`Measure::char_width`]) e o ASCII nem chega a ser medido.
//! Fonte proporcional (os campos da UI, em Inter): a largura de um
//! caractere depende dos vizinhos (kerning), então a linha lógica inteira
//! é moldada pela fonte real ([`Measure::line_xs`], o shaping do GPUI) e o
//! x de cada caractere fica em [`LineXs`], refeito só nas linhas que o
//! diário de trocas tocou, como a quebra.

use super::buffer::Change;

/// De onde vêm as larguras (a vista mede com a fonte; os testes, fixas).
pub trait Measure {
    /// Largura de `c` sozinho.
    fn char_width(&mut self, c: char) -> f32;
    /// X do começo de cada caractere de `line` e, no fim, a largura da
    /// linha (`chars + 1` valores, sem diminuir), moldada inteira.
    fn line_xs(&mut self, line: &str) -> Vec<f32>;
}

/// Sem shaping: soma as larguras de cada caractere (testes; mono).
impl<F: FnMut(char) -> f32> Measure for F {
    fn char_width(&mut self, c: char) -> f32 {
        self(c)
    }

    fn line_xs(&mut self, line: &str) -> Vec<f32> {
        let mut x = 0.0;
        let mut out = Vec::with_capacity(line.len() + 1);
        out.push(0.0);
        for c in line.chars() {
            x += self(c);
            out.push(x);
        }
        out
    }
}

/// X de cada caractere de `text` a partir dos glifos moldados (`(byte,
/// x)` em qualquer ordem) e da largura total. Caractere sem glifo próprio
/// (parte de um grafema, ligadura) fica no x do próximo glifo.
#[must_use]
pub fn xs_from_glyphs(text: &str, glyphs: &mut [(usize, f32)], width: f32) -> Vec<f32> {
    glyphs.sort_by_key(|g| g.0);
    let mut out = Vec::with_capacity(text.len() + 1);
    let (mut gi, mut last) = (0, 0.0_f32);
    for (b, _) in text.char_indices() {
        while gi < glyphs.len() && glyphs[gi].0 < b {
            gi += 1;
        }
        last = glyphs.get(gi).map_or(width, |g| g.1).max(last);
        out.push(last);
    }
    out.push(width.max(last));
    out
}

/// O x de cada caractere, por linha lógica (só fonte proporcional).
#[derive(Debug, Clone, Default)]
pub struct LineXs {
    lines: Vec<Option<Vec<f32>>>,
    shaped: usize,
}

impl LineXs {
    /// Esquece tudo (fonte mono, largura de referência nova).
    pub fn clear(&mut self) {
        self.lines.clear();
    }

    /// Põe em dia com `count` linhas: `full` refaz todas; senão só as que
    /// `changes` tocou. `line(i)` dá o texto da linha `i`.
    pub fn update(
        &mut self,
        count: usize,
        changes: &[Change],
        full: bool,
        line: &dyn Fn(usize) -> String,
        measure: &mut dyn Measure,
    ) {
        if full || self.lines.is_empty() {
            self.lines = vec![None; count];
        } else {
            splice(&mut self.lines, changes);
        }
        if self.lines.len() != count {
            self.lines = vec![None; count];
        }
        self.shaped = 0;
        for (i, xs) in self.lines.iter_mut().enumerate() {
            if xs.is_none() {
                *xs = Some(measure.line_xs(&line(i)));
                self.shaped += 1;
            }
        }
    }

    /// Linhas moldadas na última atualização (teste e medida).
    #[must_use]
    pub const fn shaped(&self) -> usize {
        self.shaped
    }

    /// Largura do caractere `k` (contando do começo da linha `line`), se
    /// a linha foi moldada.
    #[must_use]
    pub fn width(&self, line: usize, k: usize) -> Option<f32> {
        let xs = self.lines.get(line)?.as_ref()?;
        Some(xs.get(k + 1)? - xs.get(k)?)
    }

    /// A linha `line` foi moldada?
    #[must_use]
    pub fn has(&self, line: usize) -> bool {
        self.lines.get(line).is_some_and(Option::is_some)
    }
}

/// Marca como "a refazer" as linhas que as trocas tocaram (e abre ou
/// fecha linhas novas), em qualquer cache por linha lógica.
pub fn splice<T: Clone>(lines: &mut Vec<Option<T>>, changes: &[Change]) {
    for c in changes {
        let last = lines.len().saturating_sub(1);
        let (s, old_end) = (c.start_pos.0.min(last), c.old_end_pos.0.min(last));
        let fresh = c.new_end_pos.0.saturating_sub(c.start_pos.0) + 1;
        lines.splice(s..=old_end.max(s), std::iter::repeat_n(None, fresh));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn x_dos_caracteres_pelos_glifos() {
        // "AVa": o "V" encosta no "A" (kerning); "é" decomposto (e + ◌́)
        // tem um glifo só.
        let mut g = [(0, 0.0), (1, 6.5), (2, 13.0)];
        assert_eq!(xs_from_glyphs("AVa", &mut g, 19.0), [0.0, 6.5, 13.0, 19.0]);
        let text = "e\u{301}x";
        let mut g = [(3, 7.0), (0, 0.0)];
        assert_eq!(xs_from_glyphs(text, &mut g, 14.0), [0.0, 7.0, 7.0, 14.0]);
        assert_eq!(xs_from_glyphs("", &mut [], 0.0), [0.0]);
    }

    #[test]
    fn soma_quando_nao_molda() {
        let mut m = |c: char| if c == 'i' { 1.0 } else { 2.0 };
        assert_eq!(m.line_xs("iMi"), [0.0, 1.0, 3.0, 4.0]);
    }
}

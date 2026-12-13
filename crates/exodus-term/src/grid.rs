//! Tipos que o renderer lê: célula, linha, cursor e quadro.

use crate::color::Rgb;

/// Atributos de uma célula (conjunto de bits).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct CellFlags(u16);

impl CellFlags {
    /// Negrito.
    pub const BOLD: Self = Self(1);
    /// Itálico.
    pub const ITALIC: Self = Self(1 << 1);
    /// Sublinhado (qualquer estilo).
    pub const UNDERLINE: Self = Self(1 << 2);
    /// Vídeo reverso (já aplicado em `fg`/`bg`).
    pub const INVERSE: Self = Self(1 << 3);
    /// Tênue (SGR 2).
    pub const FAINT: Self = Self(1 << 4);
    /// Tachado.
    pub const STRIKETHROUGH: Self = Self(1 << 5);
    /// Invisível (SGR 8): não desenhe o texto.
    pub const INVISIBLE: Self = Self(1 << 6);
    /// Piscante.
    pub const BLINK: Self = Self(1 << 7);
    /// Caractere largo (ocupa esta coluna e a próxima).
    pub const WIDE: Self = Self(1 << 8);
    /// Segunda metade de um caractere largo: não desenhe nada.
    pub const SPACER: Self = Self(1 << 9);
    /// Fundo é o padrão do tema: o renderer pode pular o retângulo.
    pub const DEFAULT_BG: Self = Self(1 << 10);
    /// Célula dentro da seleção.
    pub const SELECTED: Self = Self(1 << 11);

    /// Nenhum atributo.
    #[must_use]
    pub const fn empty() -> Self {
        Self(0)
    }

    /// `true` se todos os bits de `other` estão ligados.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// Liga os bits de `other` quando `on` é verdadeiro.
    pub fn set(&mut self, other: Self, on: bool) {
        if on {
            self.0 |= other.0;
        } else {
            self.0 &= !other.0;
        }
    }
}

/// Uma célula da grade, com cores já resolvidas para RGB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    /// Primeiro codepoint do grafema (`' '` se vazia).
    pub ch: char,
    /// Cor do texto.
    pub fg: Rgb,
    /// Cor do fundo.
    pub bg: Rgb,
    /// Atributos.
    pub flags: CellFlags,
    text_start: u32,
    text_len: u16,
}

impl Cell {
    pub(crate) const fn new(ch: char, fg: Rgb, bg: Rgb, flags: CellFlags) -> Self {
        Self {
            ch,
            fg,
            bg,
            flags,
            text_start: 0,
            text_len: 0,
        }
    }

    pub(crate) fn set_text(&mut self, start: usize, len: usize) {
        self.text_start = u32::try_from(start).unwrap_or(u32::MAX);
        self.text_len = u16::try_from(len).unwrap_or(0);
    }

    /// `true` se o grafema tem mais de um codepoint (emoji composto etc.).
    #[must_use]
    pub const fn is_cluster(&self) -> bool {
        self.text_len > 0
    }
}

/// Uma linha visível da grade.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub(crate) cells: Vec<Cell>,
    /// Grafemas de vários codepoints, concatenados.
    pub(crate) clusters: String,
}

impl Row {
    /// Células da linha, uma por coluna.
    #[must_use]
    pub fn cells(&self) -> &[Cell] {
        &self.cells
    }

    /// Grafema completo de uma célula, para quem precisa do texto inteiro
    /// (shaping). Vazio quando a célula tem um só codepoint: use `cell.ch`.
    #[must_use]
    pub fn cluster(&self, cell: &Cell) -> &str {
        let start = cell.text_start as usize;
        let end = start + usize::from(cell.text_len);
        self.clusters.get(start..end).unwrap_or("")
    }

    /// Texto da linha (para testes e depuração), sem espaços no fim.
    #[must_use]
    pub fn text(&self) -> String {
        let mut out = String::with_capacity(self.cells.len());
        for cell in &self.cells {
            if cell.flags.contains(CellFlags::SPACER) {
                continue;
            }
            if cell.is_cluster() {
                out.push_str(self.cluster(cell));
            } else {
                out.push(cell.ch);
            }
        }
        out.truncate(out.trim_end().len());
        out
    }
}

/// Formato do cursor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CursorShape {
    /// Bloco cheio.
    #[default]
    Block,
    /// Bloco vazado (janela sem foco).
    BlockHollow,
    /// Barra vertical.
    Bar,
    /// Sublinhado.
    Underline,
}

/// Estado do cursor no quadro.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cursor {
    /// Coluna e linha na viewport; `None` se fora dela (rolada).
    pub pos: Option<(u16, u16)>,
    /// O app deixou o cursor visível (DECTCEM).
    pub visible: bool,
    /// Cursor piscante.
    pub blinking: bool,
    /// Formato.
    pub shape: CursorShape,
    /// Cor explícita do cursor (tema ou OSC 12).
    pub color: Option<Rgb>,
}

/// Quadro pronto para desenhar: a viewport inteira, com as linhas que
/// mudaram desde o quadro anterior marcadas.
#[derive(Clone, Debug, Default)]
pub struct Frame {
    pub(crate) cols: u16,
    pub(crate) rows: Vec<Row>,
    pub(crate) dirty: Vec<u16>,
    pub(crate) full: bool,
    pub(crate) cursor: Cursor,
    pub(crate) foreground: Rgb,
    pub(crate) background: Rgb,
}

impl Frame {
    /// Colunas da viewport.
    #[must_use]
    pub const fn cols(&self) -> u16 {
        self.cols
    }

    /// Linhas da viewport (índice 0 = topo).
    #[must_use]
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// Índices das linhas que mudaram desde o quadro anterior. Linha fora
    /// desta lista está igual: o renderer pode reaproveitar o que já fez.
    #[must_use]
    pub fn dirty_rows(&self) -> &[u16] {
        &self.dirty
    }

    /// `true` se tudo mudou (resize, troca de tela, tema, snapshot): redesenhe
    /// tudo. Nesse caso `dirty_rows` também lista todas as linhas.
    #[must_use]
    pub const fn is_full_redraw(&self) -> bool {
        self.full
    }

    /// Cursor.
    #[must_use]
    pub const fn cursor(&self) -> Cursor {
        self.cursor
    }

    /// Cor de texto padrão (tema resolvido).
    #[must_use]
    pub const fn foreground(&self) -> Rgb {
        self.foreground
    }

    /// Cor de fundo padrão (tema resolvido).
    #[must_use]
    pub const fn background(&self) -> Rgb {
        self.background
    }

    /// Texto da viewport, uma linha por linha da grade (para testes).
    #[must_use]
    pub fn text(&self) -> String {
        let lines: Vec<String> = self.rows.iter().map(Row::text).collect();
        lines.join("\n")
    }
}

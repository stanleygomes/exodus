//! O terminal: estado VT + leitura para o renderer.

use ghostty_vt::fmt::{Format, Formatter, FormatterOptions};
use ghostty_vt::snapshot::Decoder;
use ghostty_vt::style::Palette;
use ghostty_vt::terminal::ScrollViewport;
use ghostty_vt::{Event, Terminal, TerminalOptions};

use crate::TermError;
use crate::color::{Rgb, Theme};
use crate::grid::Frame;
use crate::render::Renderer;
use crate::search::ActiveSearch;

/// Algo que o app no terminal pediu e que a UI pode querer mostrar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TermEvent {
    /// BEL (0x07).
    Bell,
    /// Título novo (OSC 0/2).
    Title(String),
    /// Diretório atual novo (OSC 7 etc.), valor cru.
    Pwd(String),
    /// Notificação de desktop (OSC 9/777).
    Notification {
        /// Título (pode ser vazio).
        title: String,
        /// Corpo.
        body: String,
    },
    /// O programa copiou texto (OSC 52). `primary` = seleção primária do
    /// X/Wayland (colar com o botão do meio), senão a área de transferência.
    Clipboard {
        /// Para a seleção primária.
        primary: bool,
        /// O texto copiado.
        text: String,
    },
}

/// Posição do scroll da viewport, em linhas.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Scrollbar {
    /// Total de linhas (scrollback + tela).
    pub total: u64,
    /// Primeira linha visível, contando do topo do scrollback.
    pub offset: u64,
    /// Linhas visíveis.
    pub len: u64,
}

/// Um terminal: recebe os bytes VT do Rex e entrega a grade ao renderer.
///
/// **Vive na thread da UI.** A libghostty-vt não é thread-safe, então
/// `Term` é `!Send` e `!Sync`: crie, alimente e leia sempre na mesma thread
/// e mande os bytes da rede para ela por canal.
#[derive(Debug)]
pub struct Term {
    pub(crate) terminal: Terminal,
    renderer: Renderer,
    theme: Theme,
    builtin_palette: Palette,
    scrollback: usize,
    events: Vec<TermEvent>,
    pub(crate) search: Option<ActiveSearch>,
}

impl Term {
    /// Cria um terminal vazio com `scrollback` bytes de histórico
    /// (estimativa da libghostty-vt; 0 desliga o histórico).
    pub fn new(cols: u16, rows: u16, scrollback: usize) -> Result<Self, TermError> {
        let terminal = Terminal::new(TerminalOptions {
            cols,
            rows,
            max_scrollback: scrollback,
        })?;
        let builtin_palette = terminal.default_color_palette()?;
        Ok(Self {
            terminal,
            renderer: Renderer::new()?,
            theme: Theme::default(),
            builtin_palette,
            scrollback,
            events: Vec::new(),
            search: None,
        })
    }

    /// Processa bytes VT crus (saída do PTY). Caminho quente: não aloca
    /// por byte; mande pedaços grandes de uma vez.
    ///
    /// Respostas a consultas (DA, DSR...) são descartadas: quem responde ao
    /// app é o emulador do servidor, não o client.
    pub fn feed(&mut self, bytes: &[u8]) {
        self.terminal.vt_write(bytes);
        if self.terminal.has_events() {
            self.collect_events();
        }
    }

    fn collect_events(&mut self) {
        for event in self.terminal.events() {
            let mapped = match event {
                Event::Bell => TermEvent::Bell,
                Event::TitleChanged(title) => TermEvent::Title(title),
                Event::PwdChanged(pwd) => TermEvent::Pwd(pwd),
                Event::DesktopNotification { title, body } => {
                    TermEvent::Notification { title, body }
                }
                Event::ClipboardWrite(write) => match clipboard_text(&write) {
                    Some(mapped) => mapped,
                    None => continue,
                },
                _ => continue,
            };
            self.events.push(mapped);
        }
    }

    /// Troca o estado inteiro pelo snapshot Ghostty (`GHOSTSNP`) que o Rex
    /// manda no início do data stream. Bytes depois do snapshot são
    /// ignorados; devolve quantos bytes o snapshot ocupou.
    ///
    /// Tamanho, telas, modos e scrollback vêm do snapshot; o tema e o limite
    /// de scrollback deste `Term` são reaplicados por cima.
    pub fn restore_snapshot(&mut self, bytes: &[u8]) -> Result<usize, TermError> {
        let mut decoder = Decoder::new(bytes)?;
        decoder.ready()?;
        while decoder.next_page()?.is_some() {}
        let used = decoder.source_offset()?.unwrap_or(bytes.len());
        let terminal = decoder.into_terminal().ok_or(TermError::Snapshot)?;
        self.terminal = terminal;
        self.terminal
            .set_scrollback_max_bytes(Some(self.scrollback))?;
        let theme = std::mem::take(&mut self.theme);
        self.set_theme(theme)?;
        self.renderer = Renderer::new()?;
        self.renderer.invalidate();
        // A busca é presa ao terminal antigo: recomeça no novo. Falhar
        // aqui só fecha a busca; o snapshot vale.
        self.search = self
            .search
            .take()
            .and_then(|active| active.rebind(&self.terminal).ok());
        Ok(used)
    }

    /// Gera um snapshot Ghostty deste terminal (mesmo formato do Rex).
    pub fn encode_snapshot(&self) -> Result<Vec<u8>, TermError> {
        let mut out = Vec::new();
        ghostty_vt::snapshot::encode_to(&self.terminal, &mut out)?;
        Ok(out)
    }

    /// Muda o tamanho da grade (o Rex avisa com a mensagem `resize`; o
    /// tamanho do PTY é do servidor, este só acompanha).
    pub fn resize(&mut self, cols: u16, rows: u16) -> Result<(), TermError> {
        self.terminal.resize(cols, rows, 0, 0)?;
        Ok(())
    }

    /// Aplica o tema (cores padrão, cursor e paleta).
    pub fn set_theme(&mut self, theme: Theme) -> Result<(), TermError> {
        let palette = theme.palette_over(&self.builtin_palette);
        self.terminal
            .set_default_fg_color(theme.foreground.map(Into::into))?
            .set_default_bg_color(theme.background.map(Into::into))?
            .set_default_cursor_color(theme.cursor.map(Into::into))?
            .set_default_color_palette(palette)?;
        self.theme = theme;
        Ok(())
    }

    /// Tema atual.
    #[must_use]
    pub const fn theme(&self) -> &Theme {
        &self.theme
    }

    /// Atualiza e devolve o quadro da viewport. Chame uma vez por quadro;
    /// [`Frame::dirty_rows`] diz o que mudou desde a chamada anterior.
    pub fn frame(&mut self) -> Result<&Frame, TermError> {
        self.renderer.update(&self.terminal)
    }

    /// Eventos desde a última chamada (sino, título, notificação...).
    pub fn take_events(&mut self) -> Vec<TermEvent> {
        std::mem::take(&mut self.events)
    }

    /// Título atual (vazio se ninguém definiu).
    #[must_use]
    pub fn title(&self) -> &str {
        self.terminal.title().unwrap_or("")
    }

    /// Colunas e linhas atuais.
    pub fn size(&self) -> Result<(u16, u16), TermError> {
        Ok((self.terminal.cols()?, self.terminal.rows()?))
    }

    /// Rola a viewport `delta` linhas (negativo = para cima, no histórico).
    pub fn scroll(&mut self, delta: isize) {
        self.terminal.scroll_viewport(ScrollViewport::Delta(delta));
    }

    /// Volta a viewport para o fim (onde o cursor está).
    pub fn scroll_to_bottom(&mut self) {
        self.terminal.scroll_viewport(ScrollViewport::Bottom);
    }

    /// Vai para o topo do histórico.
    pub fn scroll_to_top(&mut self) {
        self.terminal.scroll_viewport(ScrollViewport::Top);
    }

    /// Posição do scroll, para desenhar a barra.
    pub fn scrollbar(&self) -> Result<Scrollbar, TermError> {
        let raw = self.terminal.scrollbar()?;
        Ok(Scrollbar {
            total: raw.total,
            offset: raw.offset,
            len: raw.len,
        })
    }

    /// Texto da tela ativa inteira (histórico + tela), sem espaços no fim
    /// das linhas. Mesmo formato do `rex capture` (texto).
    pub fn screen_text(&self) -> Result<String, TermError> {
        let options = FormatterOptions::new()
            .with_format(Format::Plain)
            .with_trim(true);
        format(&self.terminal, options)
    }

    /// `true` se o programa ligou algum modo de mouse (X10, normal, botão
    /// ou qualquer movimento): cliques e rolagem vão para o programa.
    pub fn mouse_tracking(&self) -> Result<bool, TermError> {
        Ok(self.terminal.is_mouse_tracking()?)
    }

    /// `true` se a tela alternativa está ativa (vim, less, htop...).
    pub fn alt_screen(&self) -> Result<bool, TermError> {
        Ok(self.terminal.active_screen()? == ghostty_vt::screen::Screen::Alternate)
    }

    /// Cor da paleta atual no índice (útil para testes e para o renderer
    /// desenhar elementos próprios na paleta do tema).
    pub fn palette_color(&self, index: u8) -> Result<Rgb, TermError> {
        Ok(self.terminal.color_palette()?.0[usize::from(index)].into())
    }
}

pub(crate) fn format(
    terminal: &Terminal,
    options: FormatterOptions<'_, '_>,
) -> Result<String, TermError> {
    let mut formatter = Formatter::new(terminal, options)?;
    let mut out = Vec::new();
    formatter.format_to(&mut out)?;
    Ok(String::from_utf8(out)?)
}

/// O texto de uma cópia OSC 52 (a primeira representação em texto).
/// Limpar a área de transferência (sem conteúdo) é ignorado: o programa
/// não apaga o que o usuário copiou.
fn clipboard_text(write: &ghostty_vt::terminal::ClipboardWrite) -> Option<TermEvent> {
    let content = write
        .contents
        .iter()
        .find(|c| c.mime.starts_with("text/") || c.mime.is_empty())?;
    let text = String::from_utf8_lossy(&content.data).into_owned();
    if text.is_empty() {
        return None;
    }
    let primary = !matches!(
        write.location,
        ghostty_vt::terminal::ClipboardLocation::Standard
    );
    Some(TermEvent::Clipboard { primary, text })
}

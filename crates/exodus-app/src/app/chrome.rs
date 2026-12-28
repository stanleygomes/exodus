//! Decoração própria da janela (client-side): arrastar pela área vazia
//! do topo (duplo clique maximiza, botão direito abre o menu da janela) e
//! bordas de redimensionar. Os botões da janela ficam à esquerda, como no
//! Mac (`traffic.rs`). Com decoração do servidor, nada disso é desenhado.

use gpui::AnimationExt as _;
use gpui::{
    AnyElement, BoxShadow, Corners, CursorStyle, Decorations, Div, InteractiveElement, IntoElement,
    MouseButton, ParentElement, ResizeEdge, SharedString, SpringAnimation, Styled, Transformation,
    Window, div, hsla, point, prelude::FluentBuilder, px, radians,
};

use super::theme::{self, BORDER, HOVER, TEXT};

/// Sombra em volta da janela solta (decoração própria): a superfície é
/// maior que a janela e essa faixa transparente também redimensiona.
pub(super) const SHADOW: f32 = 12.0;
/// Raio dos cantos externos da janela solta.
pub(super) const WINDOW_RADIUS: f32 = 10.0;
/// Largura da borda de redimensionar (a faixa da sombra).
const EDGE: f32 = SHADOW;

/// Decoração própria e sem lado colado (janela solta)?
fn client_free(window: &Window) -> Option<bool> {
    match window.window_decorations() {
        Decorations::Server => None,
        Decorations::Client { tiling } => {
            Some(!(tiling.top || tiling.bottom || tiling.left || tiling.right))
        }
    }
}

/// Moldura da janela: com decoração própria e janela solta, a faixa de
/// sombra em volta e os cantos arredondados (o compositor vê a superfície
/// transparente e a geometria sem a sombra); maximizada, colada num lado
/// ou com decoração do servidor, nada disso. Devolve a área externa
/// (onde ficam as bordas de redimensionar), a interna (o conteúdo) e o
/// raio dos cantos que o conteúdo deve seguir.
pub(crate) fn window_frame(window: &mut Window) -> (Div, Div, f32) {
    let outer = div().size_full().relative();
    let inner = div().size_full().relative();
    let Decorations::Client { tiling } = window.window_decorations() else {
        return (outer, inner, 0.0);
    };
    // A faixa fica sempre declarada: o GPUI já não a conta nos lados
    // colados (maximizada = colada nos quatro). Zerar ao maximizar fazia a
    // volta chegar antes de o render pôr a faixa de volta: a geometria ia com a
    // sombra dentro e o compositor (e o vidro) pintava a faixa em volta
    // da janela (dono, 2026-12-16).
    window.set_client_inset(px(SHADOW));
    let free = !(tiling.top || tiling.bottom || tiling.left || tiling.right);
    let radius = if free { WINDOW_RADIUS } else { 0.0 };
    window.set_client_corner_radii(Corners::all(px(radius)));
    let pad = |tiled: bool| px(if tiled { 0.0 } else { SHADOW });
    let outer = outer
        .pt(pad(tiling.top))
        .pb(pad(tiling.bottom))
        .pl(pad(tiling.left))
        .pr(pad(tiling.right));
    // A sombra cabe inteira na faixa (desfoque + deslocamento < SHADOW):
    // passando, a superfície cortava e ficava uma linha dura em volta da
    // janela (dono, 2026-12-14). A borda fina marca a beira sobre fundo
    // escuro, como no Mac.
    let inner = inner.rounded(px(radius)).when(free, |d| {
        d.shadow(vec![BoxShadow {
            color: hsla(0.0, 0.0, 0.0, 0.28),
            offset: point(px(0.0), px(1.0)),
            blur_radius: px(SHADOW - 5.0),
            spread_radius: px(0.0),
            inset: false,
        }])
        .border_1()
        .border_color(theme::color(BORDER))
    });
    (outer, inner, radius)
}

/// Torna `bar` a área de arrastar a janela.
pub(crate) fn draggable<E: InteractiveElement>(bar: E) -> E {
    // no-pointer: the empty title bar moves the window, it is not a button.
    bar.on_mouse_down(MouseButton::Left, |e, window, _| {
        if e.click_count >= 2 {
            window.zoom_window();
        } else {
            window.start_window_move();
        }
    })
    // no-pointer: right click on the bar opens the window menu.
    .on_mouse_down(MouseButton::Right, |e, window, _| {
        window.show_window_menu(e.position)
    })
}

/// Ícones da casca (SVG nossos, traço de 1,5 px numa grade de 16; o
/// GPUI pinta com a cor do texto). Glifos de fonte (`⚙`, `≡`, `◧`)
/// saíam de tamanhos e pesos diferentes conforme a fonte instalada.
pub(crate) mod icon {
    macro_rules! ui {
        ($name:literal) => {
            include_bytes!(concat!("../../assets/ui/", $name, ".svg"))
        };
    }
    /// Lupa (busca global).
    pub(crate) const SEARCH: &[u8] = ui!("search");
    /// Recolher/mostrar a lateral.
    pub(crate) const SIDEBAR: &[u8] = ui!("sidebar");
    /// O menu dos apps (Git · Arquivos · Notas): uma grade, não uma
    /// lateral (eles abrem como painéis).
    pub(crate) const PANEL: &[u8] = ui!("apps");
    /// Nova aba.
    pub(crate) const PLUS: &[u8] = ui!("plus");
    /// A lista de agentes na lateral (linha de pulso).
    pub(crate) const PULSE: &[u8] = ui!("pulse");
    /// Manter o computador acordado (xícara de café).
    pub(crate) const AWAKE: &[u8] = ui!("awake");
    /// Renomear (o lápis do cabeçalho da sessão).
    pub(crate) const PENCIL: &[u8] = ui!("pencil");
    /// Fechar.
    pub(crate) const CLOSE: &[u8] = ui!("close");
    /// Marcado (a escolha numa lista, como no iOS).
    pub(crate) const CHECK: &[u8] = ui!("check");
    /// Aberto.
    pub(crate) const CHEVRON_DOWN: &[u8] = ui!("chevron-down");
    /// Seguir para outra tela (o cartão do Moses).
    pub(crate) const CHEVRON_RIGHT: &[u8] = ui!("chevron-right");
    /// Configurações.
    pub(crate) const GEAR: &[u8] = ui!("gear");
    /// Nota.
    pub(crate) const NOTE: &[u8] = ui!("note");
    /// Seta para a direita (o botão do estado vazio do Moses).
    pub(crate) const ARROW_RIGHT: &[u8] = ui!("arrow-right");
    /// Relógio (as rotinas do Moses).
    pub(crate) const CLOCK: &[u8] = ui!("clock");
    /// O Moses (o app do perfil dele).
    pub(crate) const MOSES: &[u8] = ui!("settings-moses");
    /// Dividir o painel à direita.
    pub(crate) const SPLIT_RIGHT: &[u8] = ui!("split-right");
    /// Dividir o painel embaixo.
    pub(crate) const SPLIT_DOWN: &[u8] = ui!("split-down");
    /// Quebra de linha (editor).
    pub(crate) const WRAP: &[u8] = ui!("wrap");
    /// Ver as mudanças do git (editor).
    pub(crate) const DIFF: &[u8] = ui!("diff");
    /// Comparar lado a lado (editor).
    pub(crate) const COMPARE: &[u8] = ui!("compare");
    /// Formatar o documento (editor).
    pub(crate) const FORMAT: &[u8] = ui!("format");
    /// Prévia do Markdown (editor).
    pub(crate) const PREVIEW: &[u8] = ui!("eye");
    /// Salvar (editor).
    pub(crate) const SAVE: &[u8] = ui!("save");
    /// Pasta cheia: as pastas da aba Arquivos.
    pub(crate) const FOLDER: &[u8] = ui!("folder");
    /// Arquivo sem marca conhecida.
    pub(crate) const FILE: &[u8] = ui!("file");
    /// Imagem.
    pub(crate) const FILE_IMAGE: &[u8] = ui!("file-image");
    /// Arquivo compactado.
    pub(crate) const FILE_ARCHIVE: &[u8] = ui!("file-archive");
    /// Pasta: a aba Arquivos do painel direito.
    pub(crate) const FILES: &[u8] = ui!("settings-files");
    /// Git (o app nos painéis).
    pub(crate) const GIT: &[u8] = ui!("git-branch");
    /// Maximizar o painel.
    pub(crate) const MAXIMIZE: &[u8] = ui!("maximize");
    /// Voltar o painel maximizado ao layout.
    pub(crate) const RESTORE: &[u8] = ui!("restore");
    /// Minimizar a janela (traço embaixo, como no GNOME).
    pub(crate) const WINDOW_MINIMIZE: &[u8] = ui!("window-minimize");
    /// Maximizar a janela (quadrado).
    pub(crate) const WINDOW_MAXIMIZE: &[u8] = ui!("window-maximize");
    /// Restaurar a janela maximizada (dois quadrados).
    pub(crate) const WINDOW_RESTORE: &[u8] = ui!("window-restore");
    /// `>_` do terminal genérico (traço, como no Rex).
    pub(crate) const PROMPT: &[u8] = ui!("prompt");
}

/// Largura que não limita nada (o "livre" de [`show_on_hover`]).
const UNBOUNDED: f32 = 10_000.0;

/// O campo de busca em pílula, no visual da busca global (lupa à
/// esquerda, fundo do selecionado, cantos inteiros), em tamanho pequeno
/// para a lateral e os painéis. Quem chama põe o texto ou o editor.
pub(crate) fn search_pill(height: f32) -> Div {
    div()
        .flex_none()
        .h(px(height))
        .px(px(10.0))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(7.0))
        .rounded_full()
        .bg(theme::color(super::theme::SELECTED))
        .text_size(px(13.0))
        .text_color(theme::color(super::theme::TEXT_DIM))
        .child(
            gpui::svg()
                .data(icon::SEARCH)
                .flex_none()
                .size(px(14.0))
                .text_color(theme::color(super::theme::TEXT_DIM)),
        )
}

/// `el` só aparece com o mouse sobre o grupo `group` e, escondido, não
/// ocupa lugar. Nunca `hidden()` ↔ `flex()` para isso: no GPUI 0.3 o
/// hover pode mudar entre o prepaint e o paint do mesmo quadro (a linha
/// some debaixo do mouse), e o `display` trocado no meio faz pintar filho
/// que não passou pelo prepaint: o app cai ("must call prepaint before
/// paint"). Aqui só a largura máxima muda; os filhos sempre passam pelos
/// dois. `tests/hover_display.rs` reprova o padrão antigo.
pub(crate) fn show_on_hover<E>(el: E, group: impl Into<SharedString>) -> E
where
    E: InteractiveElement + Styled,
{
    el.overflow_hidden()
        .max_w(px(0.0))
        .group_hover(group, |s| s.max_w(px(UNBOUNDED)))
}

/// O contrário de [`show_on_hover`]: some com o mouse sobre o grupo.
pub(crate) fn hide_on_hover<E>(el: E, group: impl Into<SharedString>) -> E
where
    E: InteractiveElement + Styled,
{
    el.overflow_hidden()
        .group_hover(group, |s| s.max_w(px(0.0)))
}

/// Botão quadrado com um ícone SVG (`size` px, ícone de `glyph` px); a
/// cor do ícone acende no hover do botão.
pub(crate) fn svg_icon_button(
    id: impl Into<SharedString>,
    svg_bytes: &'static [u8],
    size: f32,
    glyph: f32,
) -> gpui::Stateful<Div> {
    let id: SharedString = id.into();
    icon_frame(&id, size).child(icon_glyph(&id, svg_bytes, glyph))
}

/// Botão de ícone que liga e desliga (quebra de linha): ligado, o ícone
/// fica na cor de destaque sobre um fundo dela bem de leve, como os
/// botões de liga e desliga das barras do macOS.
pub(crate) fn toggle_icon_button(
    id: impl Into<SharedString>,
    svg_bytes: &'static [u8],
    on: bool,
) -> gpui::Stateful<Div> {
    let id: SharedString = id.into();
    let frame = icon_frame(&id, 24.0);
    if on {
        frame.bg(theme::with_alpha(theme::ACCENT >> 8, 0.16)).child(
            gpui::svg()
                .data(svg_bytes)
                .size(px(14.0))
                .text_color(theme::color(theme::ACCENT)),
        )
    } else {
        frame.child(icon_glyph(&id, svg_bytes, 14.0))
    }
}

/// O `⌄` de abrir/recolher da lateral (20 px): um ícone só, que gira com
/// mola para `›` ao recolher (DESIGN.md "Movimento").
pub(crate) fn chevron_button(id: impl Into<SharedString>, collapsed: bool) -> gpui::Stateful<Div> {
    let id: SharedString = id.into();
    let angle: f32 = if collapsed { -90.0 } else { 0.0 };
    let turn = gpui::ElementId::Name(format!("{id}:turn").into());
    let glyph = icon_glyph(&id, icon::CHEVRON_DOWN, 13.0).with_spring(
        turn,
        SpringAnimation::new(crate::motion::SNAPPY).to(angle),
        |svg, deg| svg.with_transformation(Transformation::rotate(radians(deg.to_radians()))),
    );
    icon_frame(&id, 20.0).child(glyph)
}

/// A moldura dos botões de ícone (o hover pinta o fundo).
fn icon_frame(id: &SharedString, size: f32) -> gpui::Stateful<Div> {
    div()
        .id(gpui::ElementId::Name(id.clone()))
        .group(id.clone())
        .flex_none()
        .size(px(size))
        .rounded(px(if size > 22.0 { 6.0 } else { 5.0 }))
        .flex()
        .items_center()
        .justify_center()
        .hover(|s| s.bg(theme::color(HOVER)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

/// O ícone, apagado; acende no hover do botão `id`.
fn icon_glyph(id: &SharedString, svg_bytes: &'static [u8], glyph: f32) -> gpui::Svg {
    gpui::svg()
        .data(svg_bytes)
        .size(px(glyph))
        .text_color(theme::color(theme::TEXT_DIM))
        .group_hover(id.clone(), |s| s.text_color(theme::color(TEXT)))
}

/// Botão de ícone da barra e do rodapé (26 px, ícone de 15 px).
pub(crate) fn svg_button(
    id: impl Into<SharedString>,
    svg_bytes: &'static [u8],
) -> gpui::Stateful<Div> {
    svg_icon_button(id, svg_bytes, 26.0, 15.0)
}

/// Botão do rodapé da lateral (32 px, ícone de 18 px).
pub(crate) fn footer_button(
    id: impl Into<SharedString>,
    svg_bytes: &'static [u8],
) -> gpui::Stateful<Div> {
    svg_icon_button(id, svg_bytes, 32.0, 18.0)
}

/// Botão pequeno dos cabeçalhos e linhas da lateral (20 px, ícone de
/// 13 px), que em geral só aparece com o mouse em cima.
pub(crate) fn small_svg_button(
    id: impl Into<SharedString>,
    svg_bytes: &'static [u8],
) -> gpui::Stateful<Div> {
    svg_icon_button(id, svg_bytes, 20.0, 13.0)
}

/// Bordas e cantos de redimensionar (só com decoração própria e janela
/// solta).
pub(crate) fn resize_edges(window: &Window) -> Vec<AnyElement> {
    if client_free(window) != Some(true) {
        return Vec::new();
    }
    let (e, c) = (px(EDGE), px(EDGE * 2.0));
    let edges = [
        (
            ResizeEdge::Top,
            div().top_0().left(c).right(c).h(e),
            CursorStyle::ResizeUpDown,
        ),
        (
            ResizeEdge::Bottom,
            div().bottom_0().left(c).right(c).h(e),
            CursorStyle::ResizeUpDown,
        ),
        (
            ResizeEdge::Left,
            div().left_0().top(c).bottom(c).w(e),
            CursorStyle::ResizeLeftRight,
        ),
        (
            ResizeEdge::Right,
            div().right_0().top(c).bottom(c).w(e),
            CursorStyle::ResizeLeftRight,
        ),
        (
            ResizeEdge::TopLeft,
            div().top_0().left_0().size(c),
            CursorStyle::ResizeUpLeftDownRight,
        ),
        (
            ResizeEdge::TopRight,
            div().top_0().right_0().size(c),
            CursorStyle::ResizeUpRightDownLeft,
        ),
        (
            ResizeEdge::BottomLeft,
            div().bottom_0().left_0().size(c),
            CursorStyle::ResizeUpRightDownLeft,
        ),
        (
            ResizeEdge::BottomRight,
            div().bottom_0().right_0().size(c),
            CursorStyle::ResizeUpLeftDownRight,
        ),
    ];
    edges
        .into_iter()
        .map(|(edge, d, cursor)| {
            d.absolute()
                .cursor(cursor)
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    cx.stop_propagation();
                    window.start_window_resize(edge);
                })
                .into_any_element()
        })
        .collect()
}

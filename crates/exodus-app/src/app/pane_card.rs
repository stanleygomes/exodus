//! O desenho do multiplexador (`panes.rs`): a árvore de painéis da aba na
//! tela, cada painel um cartão de cantos bem arredondados (como no Rex
//! para iOS) com cabeçalho: à esquerda ícone, nome e caminho; à direita
//! dividir →, dividir ↓, maximizar e fechar. O espaço entre os cartões é
//! a alça de redimensionar (duplo clique = metade/metade).

use crate::motion::MotionExt as _;
use crate::press::Press;
use exodus_proto::BlockId;
use gpui::{
    AnyElement, AppContext, Context, Div, ElementId, InteractiveElement, IntoElement,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder,
    px,
};

use super::badge::sized_badge;
use super::chrome::{self, icon};
use super::dock::drag::{AppDrag, Target};
use super::live::PaneKey;
use super::pane_drag::PaneDrag;
use super::rows::secondary;
use super::theme::{self, ACCENT, BORDER, CARD_BG, TEXT, TEXT_DIM};
use super::{Root, TabKey};
use crate::workspace::Tab;
use crate::workspace::order::display_name;

/// Espaço entre dois painéis (é a alça de redimensionar).
pub(super) const GAP: f32 = 6.0;
/// Raio dos cartões dos painéis (ver [`theme::PANE_RADIUS`]).
pub(super) const PANE_RADIUS: f32 = theme::PANE_RADIUS;
/// Altura do cabeçalho do painel.
pub(super) const HEAD_H: f32 = 38.0;
/// Ícone do cabeçalho.
pub(super) const HEAD_ICON: f32 = 17.0;

impl Root {
    /// Um painel: cartão com cabeçalho e o terminal.
    pub(super) fn pane_card(
        &self,
        key: &TabKey,
        tab: &Tab,
        block: &BlockId,
        multi: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // Com um app focado, nenhum terminal aparece como focado.
        let focused = tab.block.as_ref() == Some(block) && self.panel.focused.is_none();
        let view = self.views.get(&PaneKey::new(key, Some(block))).cloned();
        let group = SharedString::from(format!("pane:{block}"));
        let (k, b) = (key.clone(), block.clone());
        let handle = view.as_ref().map(|v| v.focus_handle(cx));
        let border = self.pane_border(key, focused, multi);
        let (b2, b3, b4) = (block.clone(), block.clone(), block.clone());
        let card = div()
            .id(SharedString::from(format!("pane-card:{block}")))
            .group(group.clone())
            .relative()
            .on_drag_move::<PaneDrag>(
                cx.listener(move |this, e, _, cx| this.pane_drag_move(&b2, e, cx)),
            )
            .on_drop(cx.listener(move |this, d: &PaneDrag, _, cx| this.drop_pane(d, &b3, cx)))
            .on_drag_move::<AppDrag>(cx.listener(move |this, e, _, cx| {
                this.app_drag_move(Target::Block(b4.clone()), e, cx);
            }))
            .on_drop(cx.listener(|this, d: &AppDrag, _, cx| this.drop_app(d, cx)))
            .size_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .rounded(px(PANE_RADIUS))
            .border_1()
            .border_color(border)
            .overflow_hidden()
            .bg(theme::solid(CARD_BG))
            .capture_any_mouse_down(cx.listener(move |this, _, window, cx| {
                if let Some(h) = &handle {
                    window.focus(h, cx);
                }
                this.click_pane(&k, &b, cx);
            }))
            .child(self.pane_head(key, tab, block, focused, multi, group, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .children(view.map(|v| div().size_full().child(v.any_view()))),
            )
            .children(self.drop_overlay(block))
            .children(self.app_drop_overlay(&Target::Block(block.clone())));
        let closing = self
            .panes
            .closing
            .as_ref()
            .is_some_and(|(t, b)| t == key && b == block);
        if closing {
            let id = ElementId::Name(format!("pane-closing:{block}").into());
            return card
                .fade_out(id, crate::motion::COLLAPSE)
                .into_any_element();
        }
        card.into_any_element()
    }

    /// A borda do cartão: acesa no focado, só com mais de um cartão na
    /// tela (`multi` = mais de um terminal; os apps também contam).
    fn pane_border(&self, key: &TabKey, focused: bool, multi: bool) -> gpui::Hsla {
        let apps = self.dock(key).is_some_and(|d| !d.is_empty());
        if focused && (multi || apps) {
            theme::with_alpha(ACCENT >> 8, 0.45).into()
        } else {
            theme::color(BORDER)
        }
    }

    /// Cabeçalho: ícone, nome e caminho; os botões à direita (sempre no
    /// painel focado, no hover nos outros).
    #[allow(clippy::too_many_arguments)]
    fn pane_head(
        &self,
        key: &TabKey,
        tab: &Tab,
        block: &BlockId,
        focused: bool,
        multi: bool,
        group: SharedString,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let pane = tab.pane(block).unwrap_or(tab);
        let drag = PaneDrag {
            tab: key.clone(),
            block: block.clone(),
            label: display_name(pane).to_owned().into(),
        };
        let strong = focused || !multi;
        let buttons = self.pane_buttons(key, tab, block, cx);
        let buttons = if strong {
            buttons
        } else {
            chrome::show_on_hover(buttons, group)
        };
        div()
            .id(SharedString::from(format!("pane-head:{block}")))
            .when(multi, |d| {
                d.on_drag(drag, |d, _, _, cx| {
                    cx.new(|_| super::rows::Ghost(d.label.clone()))
                })
            })
            // Painel sozinho: o cabeçalho arrasta a janela (não há barra).
            .when(!multi, chrome::draggable)
            .flex_none()
            .h(px(HEAD_H))
            .pl(px(14.0))
            .pr(px(8.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .text_size(px(14.0))
            .child(sized_badge(&pane.detection, false, HEAD_ICON))
            // Nome e caminho só com a sobra (base 0): os botões vêm
            // primeiro. Num painel estreito o nome de 240 px empurrava os
            // botões para fora do cartão e não dava para fechar.
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(7.0))
                    .child(
                        div()
                            .flex_shrink_1()
                            .min_w_0()
                            .max_w(px(260.0))
                            .truncate()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme::color(if strong { TEXT } else { TEXT_DIM }))
                            .child(display_name(pane).to_owned()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(theme::color(TEXT_DIM))
                            .child(secondary(pane)),
                    ),
            )
            .children(self.pane_chips(key, pane, block, cx))
            .child(buttons)
    }

    fn pane_buttons(
        &self,
        key: &TabKey,
        tab: &Tab,
        block: &BlockId,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let zoomed = tab.zoomed.as_ref() == Some(block);
        let zoom_icon = if zoomed {
            icon::RESTORE
        } else {
            icon::MAXIMIZE
        };
        let at = Some((key.clone(), block.clone()));
        let button = |name: &str, svg: &'static [u8], tip: String| {
            chrome::svg_icon_button(format!("pane-{name}:{block}"), svg, 26.0, 15.0)
                .tooltip(super::history_tip::text(tip))
        };
        let (a1, a2, a3, a4) = (at.clone(), at.clone(), at.clone(), at);
        let (fk, fb) = (key.clone(), block.clone());
        let moses = self.moses_button(key, block, cx);
        div()
            .id(SharedString::from(format!("pane-buttons:{block}")))
            // Sem espaço nem para os botões, cortam pela esquerda: o ×
            // (o último) fica sempre à vista.
            .flex_shrink_1()
            .min_w_0()
            .overflow_hidden()
            .justify_end()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(4.0))
            .children(moses)
            .child(
                button("files", icon::FILES, t!("action.pane_files").to_owned()).on_press(
                    cx.listener(move |this, _, window, cx| {
                        this.open_files_for(&fk, &fb, window, cx)
                    }),
                ),
            )
            .child(
                button(
                    "right",
                    icon::SPLIT_RIGHT,
                    t!("action.pane_split_right").to_owned(),
                )
                .on_press(
                    cx.listener(move |this, _, _, cx| this.split_pane(a1.clone(), false, cx)),
                ),
            )
            .child(
                button(
                    "down",
                    icon::SPLIT_DOWN,
                    t!("action.pane_split_down").to_owned(),
                )
                .on_press(cx.listener(move |this, _, _, cx| this.split_pane(a2.clone(), true, cx))),
            )
            .child(
                button("zoom", zoom_icon, t!("action.pane_zoom").to_owned())
                    .on_press(cx.listener(move |this, _, _, cx| this.zoom_pane(a3.clone(), cx))),
            )
            .child(
                button("close", icon::CLOSE, t!("action.pane_close").to_owned())
                    .on_press(cx.listener(move |this, _, _, cx| this.close_pane(a4.clone(), cx))),
            )
    }

    /// Na aba do Moses: o perfil à direita volta por aqui depois de fechado.
    fn moses_button(
        &self,
        key: &TabKey,
        block: &BlockId,
        cx: &mut Context<Self>,
    ) -> Option<gpui::Stateful<Div>> {
        let mine = self
            .moses_tab()
            .is_some_and(|k| k.host == key.host && k.session == key.session);
        mine.then(|| {
            chrome::svg_icon_button(format!("pane-moses:{block}"), icon::MOSES, 26.0, 15.0)
                .tooltip(super::history_tip::text(t!("action.pane_moses").to_owned()))
                .on_press(cx.listener(|this, _, window, cx| {
                    this.toggle_app(crate::workspace::dock::App::Moses, window, cx);
                }))
        })
    }
}

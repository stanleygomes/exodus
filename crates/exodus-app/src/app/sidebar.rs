//! A lateral (DESIGN.md "Barra lateral"): host → sessões (cartões) →
//! abas, na ordem escolhida no `≡`; arrastar reordena; translúcida só
//! com vidro disponível.

use crate::motion::MotionExt as _;
use crate::press::Press;
use gpui::{
    AnyElement, AppContext, Context, ElementId, FontWeight, InteractiveElement, IntoElement,
    ParentElement, SharedString, StatefulInteractiveElement, StyleRefinement, Styled, Window, div,
    prelude::FluentBuilder, px,
};

use super::chrome;
use super::drag::{Dragged, DropTarget};
use super::pane_drag::{PaneDrag, tab_block, tab_highlight};
use super::rows::{self, Ghost};
use super::theme::{
    self, ACCENT, HOVER, PILL_RADIUS, ROW_RADIUS, ROW_SELECTED, TEXT_DIM, WINDOW_BG,
};
use super::{LOCAL_HOST, Root, SIDEBAR_W, TITLEBAR_H};
use crate::workspace::agents::core_key;
use crate::workspace::order::{display_name, session_order, tab_order};
use crate::workspace::{Host, Session, Tab, TabKey};

fn id(prefix: &str, rest: impl std::fmt::Display) -> ElementId {
    ElementId::Name(SharedString::from(format!("{prefix}:{rest}")))
}

/// Destaque de soltar só quando o alvo aceita o que está sendo arrastado.
pub(super) fn highlight(
    target: DropTarget,
    style: fn(StyleRefinement) -> StyleRefinement,
) -> impl Fn(StyleRefinement, &Dragged, &mut Window, &mut gpui::App) -> StyleRefinement + 'static {
    move |st, d, _, _| if d.accepts(&target) { style(st) } else { st }
}

impl Root {
    /// A coluna da lateral inteira.
    pub(super) fn sidebar_column(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let bg = if self.glass {
            theme::with_alpha(
                WINDOW_BG,
                theme::sidebar_opacity(self.config.appearance.glass_intensity),
            )
        } else {
            theme::solid(WINDOW_BG).into()
        };
        // Topo da lateral, como no Mac: as bolinhas da janela, recolher a
        // lateral e o `+` de host; na altura do cabeçalho dos painéis.
        let top = chrome::draggable(
            div()
                .h(px(theme::CARD_MARGIN + TITLEBAR_H))
                .pt(px(theme::CARD_MARGIN))
                .flex_none()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .px(px(8.0))
                .children(super::traffic::traffic_lights(window, cx))
                .child(self.sidebar_toggle(cx))
                .child(div().flex_1())
                .child(
                    chrome::svg_button("add-host", chrome::icon::PLUS)
                        .tooltip(super::history_tip::text(t!("sidebar.add_host")))
                        .on_press(
                            cx.listener(|this, _, window, cx| this.open_add_host(window, cx)),
                        ),
                ),
        );
        let hosts: Vec<AnyElement> = (0..self.ws.hosts.len())
            .map(|i| self.host_block(i, cx))
            .collect();
        div()
            .w(px(SIDEBAR_W))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .bg(bg)
            .rounded_l(px(self.corner))
            .text_size(px(14.0))
            .child(top)
            .child(self.sidebar_search(cx))
            .children(self.waiting_banner(cx))
            .child(
                div()
                    .id("sidebar-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(8.0))
                    .pb(px(8.0))
                    .children(hosts),
            )
            .children(self.update_card(cx))
            .child(self.sidebar_footer(cx))
    }

    fn host_block(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let host = &self.ws.hosts[index];
        let host_id = host.id.clone();
        let group = SharedString::from(format!("host-head:{}", host.id));
        let header = div()
            .id(id("host", &host.id))
            .group(group.clone())
            .min_h(px(34.0))
            .py(px(5.0))
            .px(px(8.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .rounded(px(PILL_RADIUS))
            .hover(|s| s.bg(theme::color(HOVER)))
            .on_press(cx.listener(move |this, _, _, cx| {
                this.ws.toggle_host(&host_id);
                this.model_changed(cx);
            }))
            .child(rows::host_icon(rows::host_kind(host.id == LOCAL_HOST)))
            .child(super::attention::named(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(host.label.clone()),
                self.host_attention(host),
            ))
            .children(super::host_status::status_tag(&host.status))
            .children(self.host_plus(host, &group, cx))
            .child(
                chrome::chevron_button(format!("host-fold:{}", host.id), host.collapsed)
                    .when(!host.collapsed, |d| {
                        d.invisible().group_hover(group, |st| st.visible())
                    }),
            );
        let sessions: Vec<AnyElement> = if host.collapsed {
            Vec::new()
        } else {
            session_order(host, &self.prefs)
                .into_iter()
                .enumerate()
                .map(|(pos, i)| self.session_block(host, &host.sessions[i], pos, cx))
                .collect()
        };
        div()
            .when(index > 0, |d| d.pt(px(HOST_GAP)))
            .child(header)
            .children(self.host_status_detail(host, cx))
            .when(!sessions.is_empty(), |d| {
                let list = div().children(sessions);
                d.child(list.reveal(id("sessions-open", &host.id)))
            })
            .into_any_element()
    }

    fn session_block(
        &self,
        host: &Host,
        s: &Session,
        pos: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let drag = Dragged {
            host: host.id.clone(),
            session: s.id.clone(),
            from: pos,
            tab: false,
            label: s.label.clone().into(),
        };
        let (h2, s2) = (host.id.clone(), s.id.clone());
        let target = DropTarget {
            host: host.id.clone(),
            session: s.id.clone(),
            tab: false,
        };
        let group = SharedString::from(format!("session-head:{}", s.id));
        let header = div()
            .id(id("session", &s.id))
            .group(group.clone())
            .h(px(26.0))
            .mt(px(14.0))
            .mb(px(4.0))
            .pl(px(10.0))
            .pr(px(4.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(2.0))
            .text_size(px(12.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme::color(TEXT_DIM))
            .on_drag(drag, |d, _, _, cx| cx.new(|_| Ghost(d.label.clone())))
            .drag_over::<Dragged>(highlight(target.clone(), |st| {
                st.bg(theme::color(0x3b82_f633))
            }))
            .on_drop(cx.listener(move |this, d: &Dragged, _, cx| this.drop_on(d, &target, pos, cx)))
            .on_press(Self::session_click(host, s, cx))
            .child(self.session_label(host, s))
            .child(
                chrome::small_svg_button(format!("session-new:{}", s.id), chrome::icon::PLUS)
                    .invisible()
                    .group_hover(group.clone(), |st| st.visible())
                    .on_press(cx.listener(move |this, _, _, cx| {
                        this.new_tab(Some((h2.clone(), s2.clone())), cx);
                    })),
            )
            .child(
                chrome::chevron_button(format!("session-fold:{}", s.id), s.collapsed)
                    .when(!s.collapsed, |d| {
                        d.invisible().group_hover(group, |st| st.visible())
                    })
                    .on_press(Self::session_toggle(host, s, cx)),
            );
        let tabs = self.tab_group(host, s, cx);
        div().child(header).children(tabs).into_any_element()
    }

    /// Recolhe/abre a sessão (clique no cabeçalho ou no `⌄`).
    fn session_toggle(
        host: &Host,
        s: &Session,
        cx: &mut Context<Self>,
    ) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static {
        let (h, s) = (host.id.clone(), s.id.clone());
        cx.listener(move |this, _, _, cx| {
            this.ws.toggle_session(&h, &s);
            cx.notify();
        })
    }

    /// O cartão com as abas da sessão (nada se recolhida ou vazia).
    fn tab_group(&self, host: &Host, s: &Session, cx: &mut Context<Self>) -> Option<AnyElement> {
        (!s.collapsed && !s.tabs.is_empty()).then(|| {
            let rows: Vec<AnyElement> = tab_order(s, self.prefs.tabs)
                .into_iter()
                .enumerate()
                .map(|(row_pos, i)| self.tab_row(host, s, &s.tabs[i], row_pos, cx))
                .collect();
            // Lista plana como no Rex: só a aba ativa tem fundo. Abrir a
            // sessão desdobra as abas (DESIGN.md "Movimento").
            let list = div().flex().flex_col().gap(px(2.0)).children(rows);
            list.reveal(id("tabs-open", &s.id)).into_any_element()
        })
    }

    fn tab_row(
        &self,
        host: &Host,
        s: &Session,
        tab: &Tab,
        pos: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let key = TabKey {
            host: host.id.clone(),
            session: s.id.clone(),
            window: tab.window.clone(),
        };
        let selected = self.active.as_ref() == Some(&key);
        let now = self.ws.agent_now_ms();
        let tip_on = tab.app.is_some() || tab.agent.is_some();
        let tip = tip_on.then(|| {
            let status = crate::workspace::elapsed::status_line(tab, now);
            super::history_tip::builder(core_key(&key), status, now)
        });
        let drag = Dragged {
            host: host.id.clone(),
            session: s.id.clone(),
            from: pos,
            tab: true,
            label: display_name(tab).to_owned().into(),
        };
        let group = SharedString::from(format!("row:{}", tab.window));
        let (k1, k2, k3) = (key.clone(), key.clone(), key.clone());
        let target = DropTarget {
            host: host.id.clone(),
            session: s.id.clone(),
            tab: true,
        };
        div()
            .id(id("tab", &tab.window))
            .group(group.clone())
            .min_h(px(ROW_H))
            .py(px(7.0))
            .px(px(8.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(4.0))
            .rounded(px(ROW_RADIUS))
            .when(selected, |d| d.bg(theme::color(ROW_SELECTED)))
            // A selecionada não troca de fundo no hover (no claro viraria
            // cinza em cima da pílula azul).
            .when(!selected, |d| d.hover(|st| st.bg(theme::color(HOVER))))
            .on_press(cx.listener(move |this, _, window, cx| this.activate(&k1, window, cx)))
            .on_drag(drag, |d, _, _, cx| cx.new(|_| Ghost(d.label.clone())))
            .drag_over::<Dragged>(highlight(target.clone(), |st| {
                st.border_t_2().border_color(theme::color(ACCENT))
            }))
            .on_drop(cx.listener(move |this, d: &Dragged, _, cx| this.drop_on(d, &target, pos, cx)))
            .drag_over::<PaneDrag>(tab_highlight(key.clone(), tab_block(tab)))
            .on_drop(
                cx.listener(move |this, d: &PaneDrag, _, cx| this.drop_pane_on_tab(d, &k3, cx)),
            )
            .when_some(tip, |d, tip| d.tooltip(tip))
            .child(rows::tab_line(
                tab,
                (now, selected),
                group.clone(),
                self.problem_text(&key, cx),
            ))
            .child(close_button(&tab.window, k2, group, cx))
            .into_any_element()
    }

    fn sidebar_footer(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let reopen = (self.closed > 0).then(|| {
            chrome::footer_button("reopen", chrome::icon::REOPEN)
                .on_press(cx.listener(|this, _, _, cx| this.reopen(cx)))
        });
        div()
            .h(px(44.0))
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .px(px(8.0))
            .gap(px(4.0))
            .child(self.settings_button(cx))
            .child(self.panel_footer_button(cx))
            .child(
                chrome::footer_button("sort", chrome::icon::SORT).on_press(cx.listener(
                    |this, _, _, cx| {
                        this.menu = !this.menu;
                        cx.notify();
                    },
                )),
            )
            .children(reopen)
    }
}

/// O × da linha: só com o mouse em cima, no lugar das marcas de estado
/// (não reserva espaço quando some).
fn close_button(
    window: &exodus_proto::WindowId,
    key: TabKey,
    group: SharedString,
    cx: &mut Context<Root>,
) -> impl IntoElement {
    let button = chrome::small_svg_button(format!("tab-close:{window}"), chrome::icon::CLOSE);
    chrome::show_on_hover(button, group)
        .on_press(cx.listener(move |this, _, _, cx| this.close_tab(&key, cx)))
}

impl Root {
    /// `+` do host (no hover): sessão nova naquele host. Só com conexão.
    fn host_plus(
        &self,
        host: &Host,
        group: &SharedString,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        self.control(&host.id)?;
        let id = host.id.clone();
        let button = chrome::small_svg_button(format!("host-new:{}", host.id), chrome::icon::PLUS)
            .invisible()
            .group_hover(group.clone(), |st| st.visible())
            .tooltip(super::history_tip::text(t!("action.session_new")))
            .on_press(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                let label = this.fresh_session_name(&id);
                this.create_session(&id, &label, cx);
            }));
        Some(button)
    }
}

/// Altura mínima da linha da aba (dono, 2026-12-14: mais respiro, como
/// no Rex; era 34 px).
const ROW_H: f32 = 38.0;
/// Espaço entre um host e o seguinte (era 12 px).
const HOST_GAP: f32 = 24.0;

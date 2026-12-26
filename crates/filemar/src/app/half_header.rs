//! The slim header line above each half of a split view: the half's folder and its state badges (an active filter or
//! search with × to clear it). The focused half's header carries the accent line and full-strength text; a press on
//! a header focuses its half (the half's capture handler).

use super::Root;
use crate::glyphs::{self, Glyph};
use crate::list::Scope;
use crate::tabs::Tabs;
use crate::widgets::Tooltip;
use filemar_i18n::t;
use filemar_ui_base::theme::look::{Dress as _, Part, State};
use filemar_ui_base::theme::{Palette, metrics as m, mix};
use gpui::{
    Context, Div, InteractiveElement as _, MouseButton, ParentElement as _, StatefulInteractiveElement as _,
    Styled as _, div, prelude::FluentBuilder as _, px,
};

/// The header of half `index` (`focused`: it has the focus).
pub(super) fn half_header(
    tabs: &Tabs,
    index: usize,
    focused: bool,
    p: &'static Palette,
    cx: &mut Context<Root>,
) -> Div {
    let tab = &tabs.strip().tabs()[index];
    let title = tab.title(cx).into_owned();
    let badge = tab.content().list().and_then(|list| {
        let find = list.read(cx).find();
        if !find.is_active() {
            return None;
        }
        let text = find.text().trim();
        let searching = find.scope() != Scope::Folder;
        let label = match (text.is_empty(), searching) {
            (true, _) => t("split.quick_filters").to_owned(),
            (false, false) => filemar_i18n::tf!("split.filter", text),
            (false, true) => filemar_i18n::tf!("split.search", text),
        };
        Some((label, tab.content().pane()?.clone()))
    });
    let skin = p.surface(Part::HalfHead, State::toggle(focused, true));
    let text = skin.ink_or(if focused { p.text } else { p.text_secondary });
    div()
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(m::ICON_GAP))
        .w_full()
        .h(px(m::HALF_HEADER_HEIGHT))
        .px(px(10.0))
        .border_b_1()
        .dress(&skin)
        .text_size(px(m::FONT_SMALL))
        .text_color(text)
        .child(
            div()
                .min_w_0()
                .flex_shrink(1.0)
                .truncate()
                // The list below turns its page and paints this again meanwhile.
                .opacity(tab.page_fade(cx).coming())
                .when(focused, |d| d.font_weight(p.look.sizes().titles.front_tab))
                .child(title),
        )
        .children(badge.map(|(label, pane)| {
            let tint = mix(p.layer, p.accent, 0.18);
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(2.0))
                .h(px(m::HALF_HEADER_HEIGHT - 6.0))
                .pl(px(8.0))
                .pr(px(2.0))
                .rounded(px(p.look.sizes().radii.pill))
                .bg(tint)
                .text_color(p.text)
                .child(div().max_w(px(220.0)).truncate().child(label))
                .child(
                    div()
                        .id(("half_clear", tabs.strip().tabs()[index].id().get()))
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(m::HALF_HEADER_HEIGHT - 10.0))
                        .rounded(px(p.look.sizes().radii.pill))
                        .hover(|s| s.bg(mix(tint, p.text, 0.15)))
                        .tooltip(Tooltip::text(t("split.clear_filter")))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |_, _, _, cx| pane.update(cx, |p, cx| p.clear_find(cx))))
                        .child(glyphs::glyph(Glyph::Close, 8.0, p.text_secondary)),
                )
        }))
}

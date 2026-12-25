//! The filter of the command bar: a button that opens a text field left of it filtering the shown folder (per
//! keystroke, substring or wildcards), with the quick filter chips and the summary between field and button. It opens
//! with a click on the button or Ctrl+F, and stays open while the field or the search box has the keyboard, a filter,
//! quick filter or search is active, the pointer is over it or a chip's menu is open; a click on the button while it
//! is open clears filter and quick filters and closes it. Esc clears the text, then gives the list the keyboard;
//! Enter and Down give it to the list at once.

use super::Root;
use super::part::{WinCx, WindowRequest};
use super::search_ui;
use super::search_ui::SearchUi;
use super::toolbar_fit::{BarFit, Measure};
use crate::commands::{Cmd, Command};
use crate::list::Scope;
use crate::toolbar::{self, Glyph, Item};
use crate::widgets::Tooltip;
use filemar_core::keys::{Key, KeyboardShortcut};
use filemar_fs::listing::QuickFilter;
use filemar_i18n::t;
use filemar_ui_base::theme::look::{Dress as _, Part, State};
use filemar_ui_base::theme::{Palette, metrics as m, mix};
use gpui::{
    AnyElement, Context, Entity, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

impl SearchUi {
    /// The filter part of the command bar: it takes the free width between the left buttons and the toggles and
    /// stands at its right end: the filter's button, and while open the field, chips and summary left of it (sliding
    /// open).
    /// The width it needs goes to `fit` (the command bar's groups give way to it), the width it has is measured.
    pub(super) fn filter_section(&mut self, p: &'static Palette, fit: &BarFit, wcx: &mut WinCx<'_, '_>) -> AnyElement {
        let super::chips::FilterOpen { list, shown } = self.filter_open(wcx);
        let (window, cx) = (&mut *wcx.window, &mut *wcx.cx);
        let section = div()
            .flex()
            .flex_1()
            .h_full()
            .items_center()
            .justify_end()
            // As far from the groups after it as these are from each other.
            .mr(px(-6.0))
            .overflow_hidden()
            .relative()
            .child(fit.measure(Measure::Room));
        let open = list.filter(|_| shown > 0.0 || self.bar_opening());
        let button_width = m::TOOL_BUTTON + 2.0 * p.look.sizes().tool_rim;
        let button = filter_button(open.is_some(), wcx.read.active_list().is_some(), p, cx);
        let Some(list) = open else {
            fit.set_needed(button_width);
            return section.min_w(px(button_width)).child(button).into_any_element();
        };
        let field_width = m::FILTER_FIELD_WIDTH * shown;
        let pane = wcx.read.active_pane();
        let field = self.filter_field(&list, pane.clone(), field_width, p, window, cx);
        // The summary gives way first, then the command bar's groups collapse; where that is not enough, the chips
        // are cut off at their right end (the field stays whole). Measured is the width the chips need.
        let chips_row = super::chips::chips_row(&list, p, cx).flex_none().relative().child(fit.measure(Measure::Chips));
        let chips = div()
            .flex()
            .min_w_0()
            .max_w(px(m::FILTER_CHIPS_MAX_WIDTH * shown))
            .overflow_hidden()
            .ml(px(8.0))
            .child(chips_row);
        let row = div().flex().min_w_0().items_center();
        let rest = match &pane {
            Some(pane) => super::chips::add_summary(row, &list, pane, p, Some(fit), cx),
            None => row,
        };
        // What it needs: field, chips, a search's action and the button with their margins; the summary gives way.
        let width = |what| fit.width(what).unwrap_or(0.0);
        let action = super::chips::search_action(&list, cx).map_or(0.0, |_| width(Measure::SearchAction) + 4.0);
        let summary_margin = if pane.is_some() { 8.0 } else { 0.0 };
        fit.set_needed(field_width + 8.0 + width(Measure::Chips) + summary_margin + action + 6.0 + button_width);
        section
            .id("filter_section")
            .min_w(px(field_width + button_width))
            .on_hover(cx.listener(|root, hovered: &bool, window, cx| {
                root.with_part(search_ui::at, window, cx, |s, wcx| s.bar_hovered(*hovered, wcx))
            }))
            .child(field)
            .child(chips)
            .child(rest)
            .child(div().flex_none().ml(px(6.0)).child(button))
            .into_any_element()
    }

    /// The filter's button closed the open filter: its text and quick filters are cleared and the list takes the
    /// keyboard; a search keeps its text (it belongs to the search box).
    fn close_filter(&mut self, wcx: &mut WinCx<'_, '_>) {
        if let Some(list) = wcx.read.active_list() {
            let folder = list.read(wcx.cx).find().scope() == Scope::Folder;
            if folder && let Some(pane) = wcx.read.active_pane() {
                pane.update(wcx.cx, |p, cx| p.set_find_text("", cx));
            }
            list.update(wcx.cx, |l, cx| {
                if *l.find().quick() != QuickFilter::default() {
                    l.set_quick(QuickFilter::default(), cx);
                }
            });
        }
        self.close_bar();
        wcx.request(WindowRequest::FocusList);
        wcx.request(WindowRequest::Notify);
    }

    /// The field `width` wide: the filter glyph, the text and the clear button.
    fn filter_field(
        &mut self,
        list: &Entity<crate::list::FileList>,
        pane: Option<Entity<crate::list::ListPane>>,
        width: f32,
        p: &'static Palette,
        window: &Window,
        cx: &mut Context<Root>,
    ) -> gpui::Stateful<gpui::Div> {
        // The field shows the list's filter; a search's text belongs to the search box.
        let text = {
            let find = list.read(cx).find();
            if find.scope() == Scope::Folder { find.text().to_owned() } else { String::new() }
        };
        let input = self.filter_input(&text, cx);
        let focused = input.read(cx).is_focused(window);
        let (hover, pressed) = (mix(p.content, p.text, 0.07), mix(p.content, p.text, 0.12));
        let clear = (!text.is_empty()).then(|| {
            div()
                .id("filter_clear")
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(24.0))
                .mr(px(2.0))
                .rounded(px(m::RADIUS_CONTROL as f32))
                .hover(move |s| s.bg(hover))
                .active(move |s| s.bg(pressed))
                .tooltip(Tooltip::text(format!("{}  {}", t("find.clear"), Key::Escape.label())))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |_, _, _, cx| {
                    if let Some(pane) = &pane {
                        pane.update(cx, |p, cx| p.set_find_text("", cx));
                    }
                }))
                .child(crate::find::cross(p.text_secondary))
        });
        let glyph = if text.is_empty() { p.text_secondary } else { p.accent };
        div()
            .id("filter_field")
            .flex()
            .flex_none()
            .items_center()
            .w(px(width))
            .h(px(p.look.sizes().bar_field))
            .overflow_hidden()
            .rounded(px(m::RADIUS_CONTROL as f32))
            .border_1()
            .dress(&p.surface(Part::BarField, if focused { State::Focused } else { State::Rest }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|root, _, window, cx| {
                root.with_part(search_ui::at, window, cx, |s, wcx| s.focus_filter_field(wcx.window, wcx.cx))
            }))
            .child(div().flex_none().pl(px(6.0)).child(toolbar::glyphs::icon(Glyph::Filter, glyph, false)))
            .child(div().flex_1().min_w_0().px(px(4.0)).child(input))
            .children(clear)
    }
}

/// The filter's button: it opens the filter and gives its field the keyboard, and while the filter is `open` it
/// stays at its right end, marked, and closes it.
fn filter_button(open: bool, enabled: bool, p: &'static Palette, cx: &mut Context<Root>) -> gpui::Div {
    let tip = if open { t("toolbar.close_filter") } else { t("toolbar.filter_folder") };
    let item = Item::icon("filter", Glyph::Filter)
        .enabled(enabled)
        .checked(open)
        .tooltip(Command::get(Cmd::Filter).tooltip_as(tip, cx));
    let button = toolbar::button(item, p).on_click(cx.listener(move |root, _, window, cx| {
        if !enabled {
            return;
        }
        if open {
            root.with_part(search_ui::at, window, cx, SearchUi::close_filter);
        } else {
            root.with_part(search_ui::at, window, cx, SearchUi::focus_filter);
        }
    }));
    toolbar::row(p, [button.into_any_element()])
}

/// The shortcut shown for the search box's scope "This folder": Ctrl+F belongs to the command bar's filter while
/// that is shown (`filter_field`).
pub(super) fn folder_scope_shortcut(filter_field: bool, cx: &gpui::App) -> Option<KeyboardShortcut> {
    if filter_field { None } else { crate::commands::keymap::applying(Cmd::Filter, cx) }
}

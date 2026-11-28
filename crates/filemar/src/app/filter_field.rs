//! The filter of the command bar: a button that turns in place into a text field filtering the shown folder (per
//! keystroke, substring or wildcards), with the quick filter chips (`chips.rs`) and the summary to its right in the
//! same row. It opens with a click on the button or Ctrl+F, and stays open while the field or the search box has the
//! keyboard, a filter, quick filter or search is active, the pointer is over it or a chip's menu is open. Esc clears
//! the text, then gives the list the keyboard; Enter and Down give it to the list at once.

use super::Root;
use crate::commands::{Cmd, Command};
use crate::list::Scope;
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m, mix};
use crate::toolbar::{self, Glyph, Item};
use crate::widgets::{InputEvent, TextInput, Tooltip};
use filemar_core::i18n::t;
use gpui::{
    AnyElement, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, px,
};

impl Root {
    /// The filter field with its subscription (made with the window).
    pub(super) fn new_filter_field(window: &mut Window, cx: &mut Context<Self>) -> (Entity<TextInput>, Subscription) {
        let input = cx.new(|cx| {
            let mut input = TextInput::new(window, cx).with_placeholder(t("find.filter_placeholder"));
            input.forward_keys = true;
            input
        });
        let subscription =
            cx.subscribe_in(&input, window, |root, _, e: &InputEvent, window, cx| root.filter_event(e, window, cx));
        (input, subscription)
    }

    /// Whether the command bar is shown (a shell tab, the jobs view and the full screen of one tab have none).
    pub(super) fn command_bar_shown(&self, cx: &gpui::App) -> bool {
        let tab = self.tabs.active_tab();
        !self.chrome.tab_only && !tab.terms.shell_tab && !tab.is_jobs() && Shared::get(cx).settings.show_command_bar
    }

    /// The filter field has the keyboard.
    pub(super) fn filter_focused(&self, window: &Window, cx: &gpui::App) -> bool {
        self.find.filter.read(cx).is_focused(window)
    }

    /// Ctrl+F and the filter button: the field gets the keyboard; without the command bar the search box does, in the
    /// scope "This folder". A running search stays until the first keystroke turns it into a filter.
    pub(super) fn focus_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.command_bar_shown(cx) {
            self.focus_search(Scope::Folder, window, cx);
            return;
        }
        if self.tabs.active_list().is_none() {
            return;
        }
        // The command bar acts on the tab's list.
        self.chrome.nav.edit = None;
        let input = self.find.filter.clone();
        input.update(cx, |i, cx| i.select_all(cx));
        TextInput::focus(&input, window, cx);
        cx.notify();
    }

    fn filter_event(&mut self, e: &InputEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(list) = self.tabs.active_list().cloned() else { return };
        match e {
            InputEvent::Changed => {
                let text = self.find.filter.read(cx).text().to_owned();
                list.update(cx, |l, cx| {
                    if l.find().scope != Scope::Folder {
                        l.set_find_scope(Scope::Folder, cx);
                    }
                    l.set_find_text(&text, cx);
                });
            }
            InputEvent::Cancel if !self.find.filter.read(cx).text().is_empty() => {
                list.update(cx, |l, cx| l.set_find_text("", cx));
            }
            InputEvent::Cancel => self.focus_list(window, cx),
            InputEvent::Submit | InputEvent::Key(crate::commands::key::Key::ArrowDown) => {
                list.update(cx, |l, cx| l.focus_items(window, cx))
            }
            InputEvent::Key(_) | InputEvent::BackTab | InputEvent::Paste | InputEvent::Blur => {}
        }
        cx.notify();
    }

    /// The filter part of the command bar: it takes the free width between the left buttons and the toggles and
    /// stands at its right end, the button when closed, field, chips and summary when open (sliding open).
    pub(super) fn filter_section(
        &mut self,
        p: &'static Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (list, shown) = self.filter_open(window, cx);
        let section = div().flex().flex_1().h_full().items_center().justify_end().overflow_hidden();
        let open = list.filter(|_| shown > 0.0 || self.find.bar.target() > 0.0);
        let Some(list) = open else {
            let item = Item::icon("filter", Glyph::Filter)
                .enabled(self.tabs.active_list().is_some())
                .tooltip(toolbar::tooltip(t("toolbar.filter_folder"), Some(Cmd::Filter), cx));
            let button =
                toolbar::button(item, p).on_click(cx.listener(|root, _, window, cx| root.focus_filter(window, cx)));
            return section.min_w(px(m::TOOL_BUTTON)).child(button).into_any_element();
        };
        let field_width = m::TOOL_BUTTON + (m::FILTER_FIELD_WIDTH - m::TOOL_BUTTON) * shown;
        let field = self.filter_field(&list, field_width, p, window, cx);
        // The chips keep their width (an active chip's remove button stays in reach); the summary gives way first.
        let chips = self
            .chips_row(&list, p, cx)
            .flex_shrink_0()
            .max_w(px(m::FILTER_CHIPS_MAX_WIDTH * shown))
            .overflow_hidden()
            .ml(px(8.0));
        let rest = self.add_summary(div().flex().min_w_0().items_center(), &list, p, false, cx);
        section
            .id("filter_section")
            .min_w(px(field_width))
            .on_hover(cx.listener(|root, hovered: &bool, _, cx| {
                root.find.bar_hovered = *hovered;
                cx.notify();
            }))
            .child(field)
            .child(chips)
            .child(rest)
            .into_any_element()
    }

    /// The field `width` wide: the filter glyph, the text and the clear button.
    fn filter_field(
        &mut self,
        list: &Entity<crate::list::FileList>,
        width: f32,
        p: &'static Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        // The field shows the list's filter; a search's text belongs to the search box.
        let text = {
            let find = list.read(cx).find();
            if find.scope == Scope::Folder { find.text.clone() } else { String::new() }
        };
        let input = self.find.filter.clone();
        if input.read(cx).text() != text {
            input.update(cx, |i, cx| i.set_text(text.clone(), cx));
        }
        let focused = input.read(cx).is_focused(window);
        let (hover, pressed) = (mix(p.content, p.text, 0.07), mix(p.content, p.text, 0.12));
        let clear = (!text.is_empty()).then(|| {
            let list = list.clone();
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
                .tooltip(Tooltip::text(format!("{}  Esc", t("find.clear"))))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |_, _, _, cx| list.update(cx, |l, cx| l.set_find_text("", cx))))
                .child(crate::find::cross(p.text_secondary))
        });
        let glyph = if text.is_empty() { p.text_secondary } else { p.accent };
        div()
            .id("filter_field")
            .flex()
            .flex_none()
            .items_center()
            .w(px(width))
            .h(px(m::CONTROL_HEIGHT))
            .overflow_hidden()
            .rounded(px(m::RADIUS_CONTROL as f32))
            .bg(p.content)
            .border_1()
            .border_color(if focused { p.accent } else { p.divider })
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|root, _, window, cx| TextInput::focus(&root.find.filter, window, cx)))
            .child(div().flex_none().pl(px(6.0)).child(toolbar::glyphs::icon(Glyph::Filter, glyph, false)))
            .child(div().flex_1().min_w_0().px(px(4.0)).child(input))
            .children(clear)
    }
}

/// The shortcut shown for the search box's scope "This folder": Ctrl+F belongs to the command bar's filter while
/// that is shown.
pub(super) fn folder_scope_shortcut(command_bar: bool, cx: &gpui::App) -> Option<String> {
    if command_bar { None } else { Command::get(Cmd::Filter).shortcut_label(cx) }
}

//! The window's layout: title bar with the tabs, menu bar, navigation bar, command bar, the
//! content row (navigation pane, the active tab's list with its shells, preview pane) and the status bar; popup
//! menus, the palette, dialogs, quick look, file operations, the dragged tab and the frame's resize handles on
//! top. Full screen with the current tab only (Shift+F11) shows the content row alone.

use super::Root;
use crate::commands::Cmd;
use crate::shared::Shared;
use crate::theme::{self, Palette, metrics as m};
use crate::widgets::menu;
use gpui::{
    Context, DragMoveEvent, ExternalPaths, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton,
    NavigationDirection, ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Window, canvas, div,
    prelude::FluentBuilder as _, px,
};

impl Render for Root {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::allocator::activity(cx);
        crate::anim::probe_renderer(window);
        self.sync_chrome(window, cx);
        self.release_stray_pointer(window, cx);
        crate::drop::begin_frame();
        crate::trace::first_frame(window);
        let settings = &Shared::get(cx).settings;
        let p = theme::palette(settings.theme, window);
        let (show_sidebar, show_status) = (settings.show_sidebar, settings.show_status_bar);
        let bars = !self.chrome.tab_only;
        // Full screen (F11) shows the tab bar unless the setting turns it off.
        let tab_bar = bars && (settings.fullscreen_show_tabs || !window.is_fullscreen());
        self.sync_compare(cx);
        if let Some(message) = Shared::get(cx).network.take_message() {
            self.show_message(message, true, cx);
        }
        self.follow_drives(cx);
        self.sync_shelf(cx);
        self.sync_previews(window, cx);
        let content = self.content_area(p, window, cx);
        let mut root = div()
            .id("root")
            .track_focus(&self.focus)
            .key_context("Window")
            .on_key_down(cx.listener(Self::key_down))
            .on_modifiers_changed(cx.listener(Self::modifiers_changed))
            .on_drag_move(cx.listener(Self::file_drag_moved))
            // Tabs another window's drag carries (Wayland): the gap where they land, and the drop anywhere here.
            .on_drag_move(cx.listener(|root, e: &DragMoveEvent<ExternalPaths>, _, cx| {
                // Files from another program could go on the shelf.
                root.shelf_drag_moved(!super::carries_tabs(e.drag(cx)), cx);
                root.carried_tabs_moved(e, cx);
            }))
            .on_drop(|paths: &ExternalPaths, window, cx| {
                super::drop_carried_tabs(paths, window, cx);
            })
            // Any click drops a text selection in an operation's card (a click on its text selects anew after).
            .capture_any_mouse_down(cx.listener(|root, _, _, cx| {
                root.fops.selection.update(cx, |s, cx| s.clear(cx));
                // Alt+click is not "Alt alone"; a click leaves the menu bar's keyboard mode.
                root.alt_used();
                root.menu_bar.keyboard = None;
            }))
            // Mouse back / forward buttons; a press over a half of a split view focuses it first (its capture
            // handler), so Back / Forward act on that half.
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|root, _, window, cx| root.run_command(Cmd::Back, window, cx)),
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Forward),
                cx.listener(|root, _, window, cx| root.run_command(Cmd::Forward, window, cx)),
            )
            .capture_key_down(cx.listener(|root, e: &KeyDownEvent, window, cx| {
                // A key with Alt is a shortcut, also when a focused view (the jobs view) takes it: no menu bar.
                if e.keystroke.modifiers.alt {
                    root.alt_used();
                }
                if e.keystroke.key == "escape" && (root.cancel_drag(cx) || root.close_shelf_flyout(cx)) {
                    cx.stop_propagation();
                    return;
                }
                root.quick_look_key(e, window, cx);
            }))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(p.window)
            .text_color(p.text)
            .text_size(px(m::FONT_BODY))
            .when_some(self.font.clone(), |d, font| d.font_family(font));
        if bars {
            if tab_bar {
                root = root.child(self.title_part(cx));
            }
            root = root.children(super::menu_bar::slot(self, p, window, cx)).child(self.nav_part_element(cx));
            // A shell tab has no files to act on: no command bar. Without it the quick filter chips get a bar of
            // their own.
            if self.command_bar_shown(cx) {
                root = root.child(self.command_part(cx));
            } else {
                root = root.children(self.chips_bar(p, window, cx));
            }
            root = root.children(self.compare_bar(p, window, cx));
            root = root.children(self.compare_result_bar(p, cx));
        }
        let mut row = div().flex().flex_row().flex_1().min_h_0();
        if bars && show_sidebar {
            row = row.child(self.sidebar_part(cx));
        }
        let main = div()
            .id("main_list")
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(p.content)
            .child(content)
            .children(self.edge_drop_preview(p))
            .children(self.shelf_drop_zone(p, window, cx))
            .child({
                let area = self.split.area.clone();
                canvas(move |b, _, _| area.set(b), |_, _, _, _| {}).absolute().inset_0()
            })
            .children(self.card_stack(p, window, cx));
        row = row.child(main);
        if bars {
            row = row.children(self.side_column(p, window, cx));
        }
        root = root.child(row);
        if bars && show_status {
            root = root.child(self.status_part(cx));
        }
        let root = root
            .children(self.shelf_flyout(p, window, cx))
            .children(self.shelf_flights(p, window, cx))
            .children(self.ops_layers(p, window, cx))
            .child(self.quick_look_element())
            .children(self.palette.as_ref().map(|(palette, _)| super::palette::overlay(palette, window)))
            .children(self.menu.as_ref().map(|(menu, at, _)| menu::overlay(menu, *at)))
            .children(self.dialog_overlay(p, cx))
            .children(self.drag_ghost(p, window, cx))
            .children(self.overlay(p, cx))
            .children(self.window_border(p, window, cx))
            .children(self.resize_edges(window))
            .children(self.pointer_tracker(cx))
            .children(self.carried_tracker(cx));
        if crate::ops::progress::take_frame_request() {
            crate::anim::request_frame(window, cx);
        }
        root
    }
}

impl Root {
    /// Drives or network locations came or went: the tabs showing "This PC" read it again (a letter from `subst` or
    /// a mapped share showed up in the navigation pane only).
    fn follow_drives(&mut self, cx: &mut Context<Self>) {
        let seen = Shared::get(cx).network.snapshot().drives_changed;
        if std::mem::replace(&mut self.chrome.drives_seen, seen) == seen {
            return;
        }
        for list in self.tabs.tabs.iter().filter_map(|tab| tab.list.clone()) {
            list.update(cx, |l, cx| {
                if filemar_core::virtual_folder::is_this_pc(l.folder()) {
                    l.refresh(cx);
                }
            });
        }
    }

    /// The compare totals in the status bar: a click selects the differences in that list (Edit → Select
    /// differences).
    fn status_compare(
        &self,
        text: String,
        list: gpui::Entity<crate::list::FileList>,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let hover = p.text;
        div()
            .id(("status_compare", list.entity_id().as_u64()))
            .flex_none()
            .cursor_pointer()
            .hover(move |s| s.text_color(hover).underline())
            .tooltip(crate::widgets::Tooltip::text(crate::commands::Command::get(Cmd::SelectDifferences).text()))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |root, _, window, cx| {
                list.update(cx, |l, cx| l.select_differences(cx));
                root.focus_list(window, cx);
            }))
            .child(text)
    }

    /// How many of the library's books below the folder are selected: a click shows the library again.
    fn status_below(
        &self,
        text: String,
        list: gpui::Entity<crate::list::FileList>,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        use filemar_core::settings::ViewMode;
        let hover = p.text;
        div()
            .id(("status_below", list.entity_id().as_u64()))
            .flex_none()
            .cursor_pointer()
            .hover(move |s| s.text_color(hover).underline())
            .tooltip(crate::widgets::Tooltip::text(crate::commands::Command::get(Cmd::View(ViewMode::Library)).text()))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |root, _, window, cx| {
                list.update(cx, |l, cx| l.set_mode(ViewMode::Library, cx));
                root.focus_list(window, cx);
            }))
            .child(text)
    }

    /// What the status bar shows of tab `index`'s list: items, selection, free space, compare totals, the timeline's
    /// date and unit and its message.
    fn status_section(&self, index: usize, p: &Palette, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let Some(list) = self.tabs.tabs[index].list.clone() else { return Vec::new() };
        let text = list.read(cx).status_text();
        let compare = text.compare.map(|text| self.status_compare(text, list.clone(), p, cx));
        let below = text.below.map(|text| self.status_below(text, list.clone(), p, cx));
        let mut parts = vec![div().flex_none().child(text.main).into_any_element()];
        parts.extend(below.map(IntoElement::into_any_element));
        parts.extend(compare.map(IntoElement::into_any_element));
        parts.extend(text.view.map(|text| div().flex_none().child(text).into_any_element()));
        parts.extend(text.message.map(|(text, error)| {
            div().min_w_0().truncate().when(error, |d| d.text_color(crate::list::ERROR)).child(text).into_any_element()
        }));
        parts
    }

    pub(super) fn status_bar(&self, p: &Palette, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // A split view splits the bar where its halves meet: each half's status under it.
        let halves = self.tabs.pair_of(self.tabs.active);
        let (first, second) = match halves {
            Some((left, right)) => (left, Some(right)),
            None => (self.tabs.active, None),
        };
        let left = self.status_section(first, p, cx);
        let right = second.map(|i| self.status_section(i, p, cx));
        let split_x = right.as_ref().map(|_| {
            let settings = &Shared::get(cx).settings;
            let sidebar = if settings.show_sidebar { self.chrome.sidebar_width } else { 0.0 };
            let row = self.split.row_width();
            let row = if row > 0.0 { row } else { f32::from(window.viewport_size().width) - sidebar };
            sidebar + row * self.tabs.split_ratio(first)
        });
        let width = self.chrome.status_width.clone();
        let bar = div()
            .id("status_bar")
            .relative()
            .flex()
            .flex_none()
            // Across the window: without it the bar took only its content's width, so the items meant for its
            // right end (progress, the resize grip) followed the text at the left.
            .w_full()
            .items_center()
            .h(px(m::STATUS_BAR_HEIGHT))
            .px(px(12.0))
            .gap(px(16.0))
            .bg(p.layer)
            .border_t_1()
            .border_color(p.divider)
            .text_size(px(m::FONT_SMALL))
            .text_color(p.text_secondary)
            .on_mouse_down(MouseButton::Right, cx.listener(|_, _, _, _| {}))
            .map(|bar| match (split_x, right) {
                (Some(x), Some(right)) => bar
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .gap(px(16.0))
                            .w(px((x - 12.0).max(0.0)))
                            .h_full()
                            .overflow_hidden()
                            .border_r_1()
                            .border_color(p.divider)
                            .children(left),
                    )
                    .child(div().flex().items_center().gap(px(16.0)).min_w_0().overflow_hidden().children(right)),
                _ => bar.children(left),
            })
            .children(self.ops_message(p))
            .child(div().flex_1())
            .children(self.ops_status(p, cx))
            .children(self.update_status(p, cx))
            // Room for the resize grip in the corner.
            .child(div().flex_none().w(px(m::RESIZE_GRIP - 8.0)))
            .child(canvas(move |b, _, _| width.set(f32::from(b.size.width)), |_, _, _, _| {}).absolute().inset_0());
        self.move_handle(bar, window, cx).children(self.resize_grip(p, window))
    }
}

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
    AnyElement, Context, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, NavigationDirection,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Window, canvas, div,
    prelude::FluentBuilder as _, px,
};

impl Render for Root {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let bench_frame = crate::bench::frame::begin();
        crate::allocator::activity(cx);
        crate::anim::probe_renderer(window);
        self.sync_chrome(window, cx);
        crate::drop::begin_frame();
        crate::trace::first_frame();
        let settings = &Shared::get(cx).settings;
        let p = theme::palette(settings.theme, window);
        let (show_sidebar, show_status) = (settings.show_sidebar, settings.show_status_bar);
        let preview_width = match (settings.show_preview, settings.preview_width) {
            (false, _) => 0.0,
            (true, w) if w > 0.0 => w,
            _ => m::PREVIEW_WIDTH,
        };
        let bars = !self.chrome.tab_only;
        // A file's tab gives the file the whole width: no navigation pane, preview pane or second list.
        let panes = bars && !self.tabs.active_tab().is_file();
        self.sync_plugin_events(p, cx);
        if let Some(message) = Shared::get(cx).network.take_message() {
            self.show_message(message, true, cx);
        }
        self.follow_drives(cx);
        let surface = self.surface_view_element(window, cx);
        let content: AnyElement = match (self.active_file().cloned(), self.tabs.active_list().cloned(), surface) {
            (Some(file), _, _) => {
                file.update(cx, |f, cx| f.provider_came(cx));
                file.into_any_element()
            }
            // A plugin's view the tab shows in place of its list (API 0.9).
            (None, _, Some(surface)) => surface,
            (None, Some(list), None) => list.into_any_element(),
            (None, None, None) => div().into_any_element(),
        };
        self.sync_surfaces(cx);
        self.sync_previews(window, cx);
        let content = self.tab_area(content, p, window, cx);
        let mut root = div()
            .id("root")
            .track_focus(&self.focus)
            .key_context("Window")
            .on_key_down(cx.listener(Self::key_down))
            .on_modifiers_changed(cx.listener(Self::modifiers_changed))
            .on_drag_move(cx.listener(Self::file_drag_moved))
            // Any click drops a text selection in an operation's card (a click on its text selects anew after).
            .capture_any_mouse_down(cx.listener(|root, _, _, cx| {
                root.fops.selection.update(cx, |s, cx| s.clear(cx));
                // Alt+click is not "Alt alone"; a click leaves the menu bar's keyboard mode.
                root.alt_used();
                root.menu_bar.keyboard = None;
            }))
            // Mouse back / forward buttons; a press over the second list focuses it first (its capture handler),
            // so Back / Forward act on that list.
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|root, _, window, cx| root.run_command(Cmd::Back, window, cx)),
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Forward),
                cx.listener(|root, _, window, cx| root.run_command(Cmd::Forward, window, cx)),
            )
            .capture_key_down(cx.listener(|root, e: &KeyDownEvent, window, cx| {
                if e.keystroke.key == "escape" && root.cancel_drag(cx) {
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
            root = root
                .child(self.title_part(cx))
                .children(super::menu_bar::slot(self, p, window, cx))
                .child(self.nav_part_element(cx));
            // A shell tab or a file's tab has no files to act on: no command bar.
            let tab = self.tabs.active_tab();
            if !tab.terms.shell_tab && !tab.is_file() && Shared::get(cx).settings.show_command_bar {
                root = root.child(self.command_part(cx));
                root = root.children(self.plugin_toolbars_part(cx));
            }
            root = root.children(self.chips_bar(p, window, cx));
        }
        root = root.children(self.plugin_silent_bars(p, cx));
        let mut row = div().flex().flex_row().flex_1().min_h_0();
        if panes && show_sidebar {
            row = row.child(self.sidebar_part(cx));
        }
        let main = div()
            .id("main_list")
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(p.content)
            .capture_any_mouse_down(cx.listener(|root, _, _, cx| root.set_second_focused(false, cx)))
            .child(content)
            .children(self.main_list_marker(p))
            .children(self.card_stack(p, window, cx));
        row = row.child(main);
        let sidebar_width = if panes && show_sidebar { self.chrome.sidebar_width } else { 0.0 };
        let row_width =
            f32::from(window.viewport_size().width) - sidebar_width - if panes { preview_width } else { 0.0 };
        if !self.tabs.active_tab().is_file() {
            row = row.children(self.second_pane(row_width, p, cx));
        }
        if panes {
            row = row.children(self.preview_pane_element());
        }
        root = root.child(row);
        if bars && show_status {
            root = root.child(self.status_part(cx));
        }
        let root = root
            .children(self.plugin_notes(p, cx))
            .children(self.ops_layers(p, window, cx))
            .child(self.quick_look_element())
            .children(self.palette.as_ref().map(|(palette, _)| super::palette::overlay(palette, window)))
            .children(self.menu.as_ref().map(|(menu, at, _)| menu::overlay(menu, *at)))
            .children(self.dialog_overlay(p, cx))
            .children(self.drag_ghost(p, window.scale_factor(), cx))
            .children(self.overlay(p, cx))
            .children(self.window_border(p, window, cx))
            .children(self.resize_edges(window))
            .children(self.pointer_tracker(cx));
        if crate::ops::progress::take_frame_request() {
            crate::anim::request_frame(window, cx);
        }
        crate::bench::frame::timed(bench_frame, root, window, || self.bench_list_state(cx))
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

    pub(super) fn status_bar(&self, p: &Palette, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut status = String::new();
        let (mut message, mut link) = (None, None);
        if let Some(list) = self.tabs.active_list() {
            let list = list.read(cx);
            let text = list.status_text();
            // A plugin's level counts its nodes only where its profile asks for it.
            let offered = list.in_vfs_level().then(|| crate::plugins::vfs::offers::Offered::of(list.folder()));
            let counts =
                offered.flatten().is_none_or(|o| o.profile.flags & filemar_plugin_api::abi::PROFILE_COUNTS != 0);
            status = match (counts, list.is_loading()) {
                (true, _) => text.main,
                (false, true) => filemar_core::i18n::t("Loading …").to_owned(),
                (false, false) => String::new(),
            };
            list.plugin_statuses(&mut status, cx);
            if let Some(rest) = status.strip_prefix("  ·  ") {
                status = rest.to_owned();
            }
            (message, link) = (text.message, text.link);
        }
        let width = self.chrome.status_width.clone();
        let bar = div()
            .id("status_bar")
            .relative()
            .flex()
            .flex_none()
            // Across the window: without it the bar took only its content's width, so the items meant for its
            // right end (plugins, progress, the resize grip) followed the text at the left.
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
            .child(div().flex_none().child(status))
            .children(message.map(|(text, error)| {
                div().min_w_0().truncate().when(error, |d| d.text_color(crate::list::ERROR)).child(text)
            }))
            .children(link.map(|(title, key)| {
                div()
                    .id("status_link")
                    .flex_none()
                    .text_color(p.accent)
                    .cursor_pointer()
                    .hover(|s| s.underline())
                    .child(title)
                    .on_click(cx.listener(move |root, _, _, cx| root.run_plugin_command(&key, None, cx)))
            }))
            .children(self.ops_message(p))
            .child(div().flex_1())
            .children(self.plugin_status_items(p, cx))
            .children(self.plugin_progress_status(p, cx))
            .children(self.ops_status(p, cx))
            .children(self.update_status(p, cx))
            // Room for the resize grip in the corner.
            .child(div().flex_none().w(px(m::RESIZE_GRIP - 8.0)))
            .child(canvas(move |b, _, _| width.set(f32::from(b.size.width)), |_, _, _, _| {}).absolute().inset_0());
        self.move_handle(bar, window, cx).children(self.resize_grip(p, window))
    }
}

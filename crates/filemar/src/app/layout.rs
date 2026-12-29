//! The window's layout: title bar with the tabs, menu bar, navigation bar, command bar, the
//! content row (navigation pane, the active tab's list with its shells, preview pane) and the status bar; popup
//! menus, the palette, dialogs, quick look, file operations, the dragged tab and the frame's resize handles on
//! top. Shell tabs alone (both halves of a split view) show the title bar and the shells, the menu bar only after Alt;
//! full screen with the current tab only (Shift+F11) shows the content row alone.

use super::Root;
use super::compare;
use super::file_ops;
use super::frame;
use super::menus;
use super::nav_pane;
use super::nav_pane::NavPane;
use super::parts::Kind;
use super::preview;
use super::search_ui;
use super::shelf;
use super::workspace;
use crate::app_state::settings_store::SettingsStore;
use crate::commands::Cmd;
use crate::network::NetworkMonitor;
use crate::tabs::Tabs;
use filemar_core::keys::Key;
use filemar_core::toolbar::ToolbarGroup;
use filemar_ui_base::keys::Pressed;
use filemar_ui_base::notice::Notice;
use filemar_ui_base::theme::look::{Dress as _, Part, State};
use filemar_ui_base::theme::{self, Palette, metrics as m};
use gpui::{
    AnyElement, Context, Div, DragMoveEvent, ExternalPaths, InteractiveElement as _, IntoElement, KeyDownEvent,
    MouseButton, NavigationDirection, ParentElement as _, Render, Styled as _, Window, div,
    prelude::FluentBuilder as _, px, relative,
};

impl Render for Root {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::allocator::activity(cx);
        filemar_ui_base::anim::probe_renderer(window);
        crate::icons::begin_frame(cx.entity_id(), cx);
        self.sync_chrome(window, cx);
        self.workspace.release_stray_pointer(window, cx);
        crate::drop::begin_frame(cx);
        super::system_menu::follow(self.win_read(), window, cx);
        filemar_ui_base::trace::first_frame();
        theme::cover(self.dialogs.is_open() || self.transfers.dialogs.is_open(), window, cx);
        let settings = SettingsStore::read(cx);
        let p = theme::palette_behind(settings.appearance.theme, window, cx);
        let front = theme::palette(settings.appearance.theme, window, cx);
        let (show_sidebar, show_status) = (settings.layout.show_sidebar, settings.layout.show_status_bar);
        let bar_mode = self.bar_mode();
        let tab_bar = bar_mode.title_bar(window.is_fullscreen(), settings);
        self.with_part(compare::at, window, cx, |c, wcx| c.sync(wcx.read, wcx.cx));
        if let Some(failure) = NetworkMonitor::get(cx).take_failure() {
            self.show_message(Notice::failure(failure), cx);
        }
        self.with_part(nav_pane::at, window, cx, |p, wcx| follow_drives(p, wcx.read.tabs(), wcx.cx));
        self.with_part(shelf::at, window, cx, |s, wcx| s.sync(wcx.cx));
        // Something of filemar's may lie over the preview pane, where the system's native preview would stay on top
        // (besides quick look): a dialog or question, a popup menu, a menu of the menu bar, the command palette.
        let others_cover = self.is_modal() || self.bars.cover_content();
        self.with_part(preview::at, window, cx, |p, wcx| p.sync(others_cover, wcx));
        let content = self.with_part(workspace::at, window, cx, |w, wcx| w.split.render(&w.tabs, p, wcx));
        // The panes stand in the look's room, if it has one; shells alone fill the window.
        let stage = p.stage().filter(|_| bar_mode.tool_bars());
        let gap = px(if bar_mode.tool_bars() { p.pane_gap() } else { 0.0 });
        let room = stage.is_some().then(|| self.bars.backdrop(cx));
        let mut root = div()
            .id("root")
            .track_focus(&self.focus)
            .key_context(crate::widgets::KeyContext::Window.as_str())
            .on_key_down(cx.listener(Self::key_down))
            .on_modifiers_changed(cx.listener(|root, e: &gpui::ModifiersChangedEvent, window, cx| {
                // Alt alone does nothing while a dialog or an overlay is open (they are modal).
                let modal = root.is_modal();
                root.with_part(menus::at, window, cx, |m, wcx| m.modifiers_changed(e.modifiers, modal, wcx));
            }))
            .on_drag_move(cx.listener(super::dnd::file_drag_moved))
            // Tabs another window's drag carries (Wayland): the gap where they land, and the drop anywhere here.
            .on_drag_move(cx.listener(|root, e: &DragMoveEvent<ExternalPaths>, window, cx| {
                // Files from another program could go on the shelf.
                let takes = !super::tab_drag_out::carries_tabs(e.drag(cx));
                root.with_part(shelf::at, window, cx, |s, wcx| s.drag_moved(shelf::DragOver::of(takes), wcx.cx));
                if super::tab_drag_out::carries_tabs(e.drag(cx)) {
                    root.with_part(workspace::at, window, cx, |w, wcx| w.moves().carried_moved(e, wcx));
                }
            }))
            .on_drop(|paths: &ExternalPaths, window, cx| {
                super::tab_drag_out::drop_carried_tabs(paths, window, cx);
            })
            // Any click drops a text selection in an operation's card (a click on its text selects anew after).
            .capture_any_mouse_down(cx.listener(|root, _, window, cx| {
                root.transfers.cards.selection().update(cx, |s, cx| s.clear(cx));
                // Alt+click is not "Alt alone"; a click leaves the menu bar's keyboard mode.
                root.with_part(menus::at, window, cx, |m, _| {
                    m.bar_mut().alt_used();
                    m.bar_mut().leave_keyboard();
                });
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
                    root.with_part(menus::at, window, cx, |m, _| m.bar_mut().alt_used());
                }
                if Key::of(&e.keystroke) == Some(Key::Escape)
                    && (root.with_part(workspace::at, window, cx, |w, wcx| w.moves().cancel_drag(wcx))
                        || root.with_part(shelf::at, window, cx, |s, wcx| s.close_flyout(wcx.cx)))
                {
                    cx.stop_propagation();
                    return;
                }
                root.with_part(preview::at, window, cx, |p, wcx| p.key(e, wcx));
            }))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(p.window)
            .children(room)
            .text_color(p.text)
            .text_size(px(m::FONT_BODY))
            .when_some(self.bars.frame().font(), |d, font| d.font_family(font));
        if tab_bar {
            root = root.child(self.bars.view(Kind::TitleBar, self.panes.pane().sidebar_width(), p, cx));
        }
        // The bars below the tabs lie on one frame.
        let mut bars = div().flex().flex_col().flex_none().w_full().dress(&p.surface(Part::Frame, State::Rest));
        bars = bars.children(super::menu_bar::slot(self, bar_mode, p, window, cx));
        if bar_mode.tool_bars() {
            bars = bars.child(self.bars.view(Kind::NavBar, self.panes.pane().sidebar_width(), p, cx));
            // Without the command bar or without its filter the quick filter chips get a bar of their own, right
            // below the navigation bar whose search box filters then.
            if !self.win_read().toolbar_group_shown(ToolbarGroup::Filter, cx) {
                bars = bars.children(self.with_part(search_ui::at, window, cx, |s, wcx| s.chips_bar(p, wcx)));
            }
            // A shell tab has no files to act on: no command bar.
            if self.win_read().command_bar_shown(cx) {
                bars = bars.child(self.bars.view(Kind::CommandBar, self.panes.pane().sidebar_width(), p, cx));
            }
            let buttons = {
                let states = super::command_state::CommandStates::of(self, window, cx);
                super::compare_bar::BUTTONS.map(|button| button.ready(states.enabled(button.cmd, cx)))
            };
            bars = bars.children(self.with_part(compare::at, window, cx, |c, wcx| c.bar(buttons, p, wcx)));
            bars = bars.children(self.with_part(compare::at, window, cx, |c, wcx| c.result_bar(p, wcx)));
        }
        // What lies below the title bar stands in the look's colored frame, if it has one.
        let edge = px(frame::margin(p, window));
        let ground = (edge > px(0.0)).then(|| {
            let ground = div().absolute().top_0().bottom(edge).left(edge).right(edge);
            ground.dress(&p.surface(Part::WindowBody, State::Rest))
        });
        let mut body = div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .px(edge)
            .pb(edge)
            .children(ground)
            .child(bars);
        let status = bar_mode.status_bar() && show_status;
        // The status bar is the floor the panes stand on.
        let mirrored = status && stage.is_some();
        let mut row = div().flex().flex_row().flex_1().min_h_0().gap(gap).px(gap).pt(gap);
        if bar_mode.side_panes() && show_sidebar {
            let sidebar = self.bars.view(Kind::Sidebar, self.panes.pane().sidebar_width(), p, cx);
            row = row.child(standing(sidebar, mirrored, p));
        }
        let main = div()
            .id("main_list")
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(p.content)
            .when(bar_mode.tool_bars(), |d| d.dress(&p.surface(Part::Files, State::Rest)))
            .child(content)
            .children(self.workspace.split.edge_preview(p))
            .children(self.with_part(shelf::at, window, cx, |s, wcx| s.drop_zone(p, wcx.window, wcx.cx)))
            .child(self.workspace.split.area_probe())
            .children(self.with_part(file_ops::at, window, cx, |t, wcx| t.cards.render(p, t.undo.top(), wcx)));
        row = row.child(main.when(mirrored, |d| d.child(reflection(p))));
        if bar_mode.side_panes() {
            row = row.children(self.panes.side_column(p, window, cx).map(|column| standing(column, mirrored, p)));
        }
        // Without a status bar the panes keep their distance to the window's edge.
        body = body.child(row.when(!status, |d| d.pb(gap)));
        if status {
            body = body.child(self.bars.view(Kind::StatusBar, self.panes.pane().sidebar_width(), p, cx));
        }
        let root = root
            .child(body)
            .children(self.panes.shelf().flyout(
                self.win_read().toolbar_group_shown(ToolbarGroup::Program, cx),
                p,
                window,
                cx,
            ))
            .children(self.with_part(shelf::at, window, cx, |s, wcx| s.flights(p, wcx.window, wcx.cx)))
            .children(self.with_part(file_ops::at, window, cx, |t, wcx| t.dialogs.render(front, wcx)))
            .child(self.panes.preview().quick_look_element())
            .children(self.bars.palette().overlay(window, cx))
            .children(self.bars.menus().veil_overlay(p, cx))
            .children(self.bars.menus().popup_overlay(cx))
            .children(self.dialogs.overlay(front, window, cx))
            .children(super::tab_drag::ghost(&self.workspace.tabs, p, window, cx))
            .children(super::overlay::render(self.bars.frame(), p, cx))
            .children(self.with_part(frame::at, window, cx, |f, wcx| f.border(p, wcx)))
            .children(super::frame::resize_edges(window))
            .children(super::tab_drag::pointer_tracker(
                self.workspace.tabs.bar().follows_pointer() || self.panes.pane().sidebar.resizing(),
                cx,
            ))
            .children(super::tab_drag_out::carried_tracker(&self.workspace.tabs, cx));
        if crate::ops::progress::take_frame_request() {
            filemar_ui_base::anim::request_frame(window, cx);
        }
        root
    }
}

/// What the floor mirrors of the pane it is added to.
fn reflection(p: &Palette) -> Div {
    div()
        .absolute()
        .left_0()
        .right_0()
        .top(relative(1.0))
        .mt(px(1.0))
        .h(px(m::STATUS_BAR_HEIGHT))
        .dress(&p.surface(Part::Reflection, State::Rest))
}

/// A pane beside the file list, `mirrored` by the floor.
fn standing(pane: AnyElement, mirrored: bool, p: &Palette) -> AnyElement {
    if !mirrored {
        return pane;
    }
    div().relative().flex_none().h_full().child(pane).child(reflection(p)).into_any_element()
}

/// Drives or network locations came or went: the tabs showing "This PC" read it again (a letter from `subst` or
/// a mapped share showed up in the navigation pane only).
fn follow_drives(pane: &mut NavPane, tabs: &Tabs, cx: &mut Context<Root>) {
    let seen = NetworkMonitor::get(cx).snapshot().drives_changed;
    if !pane.drives_changed(seen) {
        return;
    }
    for list in tabs.strip().tabs().iter().filter_map(|tab| tab.content().list().cloned()) {
        list.update(cx, |l, cx| {
            if matches!(l.place(), Some(filemar_fs::path::Place::ThisPc)) {
                l.refresh(cx);
            }
        });
    }
}

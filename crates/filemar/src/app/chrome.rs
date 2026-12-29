//! The window's bookkeeping: connecting it to the registry, and after every change the window's entry in the
//! registry (other windows list it), its title and a session save. The frame's own state is `Frame`, the entry and
//! the session are `WindowLink`.

use super::Root;
use super::window_link;
use super::window_link::WindowLink;
use super::workspace;
use super::workspace::Workspace;
use crate::window_list;
use gpui::{Context, Window};

impl Root {
    /// Connects the window to the registry: closing, moving and resizing, activation; and to the system's light or
    /// dark appearance.
    pub(super) fn init_chrome(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let weak = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            weak.update(cx, |root, cx| root.with_part(window_link::at, window, cx, WindowLink::close_requested))
                .unwrap_or(true)
        });
        let bounds = cx.observe_window_bounds(window, |root, window, cx| {
            root.with_part(super::frame::at, window, cx, |f, wcx| f.track_geometry(wcx.window, wcx.cx));
            root.with_part(window_link::at, window, cx, |l, wcx| l.publish(wcx));
            window_list::schedule_save(cx);
        });
        let activation = cx.observe_window_activation(window, |root, window, cx| {
            root.with_part(super::menus::at, window, cx, |m, wcx| m.bar_mut().alt_reset(wcx.window));
            // A look may draw an inactive window differently.
            if filemar_ui_base::theme::palette(
                crate::app_state::settings_store::SettingsStore::read(cx).appearance.theme,
                window,
                cx,
            )
            .look
            .shows_activity()
            {
                window.refresh();
            }
            if window.is_window_active() {
                window_list::activated(&root.id, cx);
                // Another filemar process may have changed the settings or the projects meanwhile.
                crate::app_state::settings_store::SettingsStore::look(cx);
                crate::app_state::office_store::OfficeStore::look(cx);
            }
        });
        // The System theme follows the OS: when that changes between light and dark, everything is drawn anew.
        let appearance = cx.observe_window_appearance(window, |_, window, _| window.refresh());
        // The desktop's settings may move the system's window buttons, which some looks show.
        let buttons = window.observe_button_layout_changed(|window, _| window.refresh());
        self.link.set_observers(vec![bounds, activation, appearance, buttons]);
        // Windows: GPUI's drop target takes file paths only; virtual files (Outlook attachments) come through
        // the platform's wrapper in front of it.
        if let Some(native) = super::frame::native_window(window) {
            filemar_platform::ui_thread().accept_virtual_files(native);
        }
        self.with_part(super::frame::at, window, cx, |f, wcx| f.track_geometry(wcx.window, wcx.cx));
        self.with_part(window_link::at, window, cx, |l, wcx| l.publish(wcx));
    }

    /// Bookkeeping before drawing: the active tab's list, the session, the registry and the window title.
    pub(super) fn sync_chrome(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.with_part(workspace::at, window, cx, Workspace::before_frame);
        let name = self.workspace.tabs.strip().active_tab().title(cx).into_owned();
        let bare = crate::app_state::settings_store::SettingsStore::read(cx).terminal.shell_tabs_without_bars;
        let title_changed =
            self.with_part(super::frame::at, window, cx, |f, wcx| f.sync_frame(&name, bare, wcx.window));
        if self.workspace.tabs.take_changed() || title_changed {
            self.with_part(window_link::at, window, cx, |l, wcx| l.publish(wcx));
            window_list::schedule_save(cx);
        }
    }
}

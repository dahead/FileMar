//! "Disconnect …" on both systems: the network drives and mounts the network monitor knows (Windows also the
//! remembered drives that are not connected) and the SFTP / FTP servers filemar is connected to, with a
//! "Disconnect" button each, and the servers "Connect to server" remembers with "Forget". The list follows the monitor and the settings while the dialog is open; nothing is
//! asked again (a share disconnected by mistake is connected again from Network or "Connect to server").

use crate::app_state::settings_store::SettingsStore;
use crate::network::NetworkMonitor;
use crate::widgets::{self, controls, modal};
use filemar_core::keys::Key;
use filemar_fs::path::{LocalPath, Server};
use filemar_i18n::t;
use filemar_platform::{LocationGroup, LocationKind};
use filemar_ui_base::keys::Pressed;
use filemar_ui_base::theme::metrics as m;
use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

#[derive(Clone)]
pub(crate) enum DisconnectEvent {
    Close,
    Disconnect(DisconnectTarget),
    /// Forget a remembered server (its address).
    Forget(filemar_fs::server::ServerAddress),
}

/// What "Disconnect" ends.
#[derive(Clone)]
pub(crate) enum DisconnectTarget {
    /// The system's network drive or mount at this path.
    NetworkDrive(LocalPath),
    /// filemar's own connection to this server.
    Server(Server),
}

pub(crate) struct Disconnect {
    focus: FocusHandle,
}

impl EventEmitter<DisconnectEvent> for Disconnect {}

impl Focusable for Disconnect {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// One entry: name, what it is connected to, and what its button does.
struct Entry {
    name: String,
    detail: String,
    action: DisconnectEvent,
}

impl Disconnect {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        // The list follows the network monitor and the settings.
        cx.observe_global::<SettingsStore>(|_, cx| cx.notify()).detach();
        Self { focus: cx.focus_handle() }
    }

    fn entries(cx: &App) -> Vec<Entry> {
        let settings = SettingsStore::read(cx);
        let net = NetworkMonitor::get(cx).snapshot();
        let mut entries: Vec<Entry> = net
            .locations
            .iter()
            .filter(|l| l.group == LocationGroup::Network && matches!(l.kind, LocationKind::NetworkDrive { .. }))
            .map(|l| Entry {
                name: l.label().into_owned(),
                detail: l.network.as_ref().map_or_else(|| l.path.to_string_lossy().into_owned(), ToString::to_string),
                action: DisconnectEvent::Disconnect(DisconnectTarget::NetworkDrive(l.path.clone())),
            })
            .collect();
        entries.extend(filemar_remote::hub().connected().into_iter().map(|server| Entry {
            name: server.to_string(),
            detail: t("connect.connected_by_filemar").to_owned(),
            action: DisconnectEvent::Disconnect(DisconnectTarget::Server(server)),
        }));
        entries.extend(settings.tools.cloud.servers.iter().map(|s| Entry {
            name: s.address.to_string(),
            detail: s.user.as_ref().map_or_else(|| t("connect.remembered").to_owned(), ToString::to_string),
            action: DisconnectEvent::Forget(s.address.clone()),
        }));
        entries
    }
}

impl Render for Disconnect {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = filemar_ui_base::theme::palette(SettingsStore::read(cx).appearance.theme, window, cx);
        let entries = Self::entries(cx);
        let mut list = div().flex().flex_col().mt(px(12.0)).gap(px(m::SETTINGS_SPACE_S));
        if entries.is_empty() {
            list = list.child(div().text_color(p.text_secondary).child(t("connect.nothing_connected")));
        }
        for (i, entry) in entries.into_iter().enumerate() {
            let label = match entry.action {
                DisconnectEvent::Forget(_) => t("connect.forget"),
                DisconnectEvent::Disconnect(_) | DisconnectEvent::Close => t("common.disconnect"),
            };
            let action = entry.action;
            let button = widgets::button(("disconnect", i), label, p)
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(action.clone())));
            let text = div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(div().overflow_hidden().whitespace_nowrap().text_ellipsis().child(entry.name))
                .child(
                    div()
                        .text_size(px(m::FONT_SMALL))
                        .text_color(p.text_secondary)
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(entry.detail),
                );
            list = list.child(div().flex().items_center().gap(px(m::SETTINGS_SPACE_M)).child(text).child(button));
        }
        let close = widgets::primary_button("disconnect_close", t("common.close"), p)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(DisconnectEvent::Close)));
        modal::dialog_frame(m::CONFIRM_WIDTH + 60.0, p, cx)
            .id("disconnect")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|_, e: &KeyDownEvent, _, cx| {
                if matches!(Key::of(&e.keystroke), Some(Key::Escape | Key::Enter)) {
                    cx.stop_propagation();
                    cx.emit(DisconnectEvent::Close);
                }
            }))
            .child(controls::heading(t("connect.disconnect_title"), m::FONT_HEADING, p))
            .child(list)
            .child(modal::button_row([close.into_any_element()], p))
    }
}

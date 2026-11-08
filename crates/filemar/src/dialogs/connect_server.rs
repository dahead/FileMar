//! "Connect to server …" (Linux, Nautilus' "Other Locations"): an address like `smb://server/share` or
//! `sftp://host/folder`, optionally a user name and password (empty: anonymous). Connecting runs on a worker
//! (`Platform::connect_server`, GVFS); the dialog shows that it is busy and stays open with the reason when it
//! fails, so the input can be corrected. On success the window shows the share.

use super::{cycle_focus, spawn_worker};
use crate::shared::Shared;
use crate::theme::metrics as m;
use crate::widgets::{self, InputEvent, TextInput, controls, modal};
use filemar_core::i18n::t;
use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use std::path::PathBuf;

pub enum ConnectEvent {
    Cancel,
    /// Connected: the share's folder.
    Connected(PathBuf),
}

pub struct ConnectServer {
    address: Entity<TextInput>,
    user: Entity<TextInput>,
    password: Entity<TextInput>,
    busy: bool,
    error: Option<String>,
}

impl EventEmitter<ConnectEvent> for ConnectServer {}

impl Focusable for ConnectServer {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.address.read(cx).focus_handle(cx)
    }
}

impl ConnectServer {
    /// `last` is the address connected last in this window.
    pub fn new(last: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = |placeholder: &'static str, masked: bool, window: &mut Window, cx: &mut Context<Self>| {
            let input = cx.new(|cx| {
                let mut input = TextInput::new(window, cx).with_placeholder(placeholder);
                input.masked = masked;
                input
            });
            cx.subscribe(&input, |this, _, e: &InputEvent, cx| match e {
                InputEvent::Submit => this.connect(cx),
                InputEvent::Cancel => cx.emit(ConnectEvent::Cancel),
                InputEvent::Changed => {
                    this.error = None;
                    cx.notify();
                }
                _ => {}
            })
            .detach();
            input
        };
        let address = field("smb://server/share", false, window, cx);
        address.update(cx, |a, cx| {
            a.set_text(last, cx);
            a.select_all(cx);
        });
        let user = field(t("Optional"), false, window, cx);
        let password = field(t("Optional"), true, window, cx);
        Self { address, user, password, busy: false, error: None }
    }

    /// The address names a scheme (`smb://…`): the hint says what is expected while it does not.
    fn valid(&self, cx: &App) -> bool {
        let text = self.address.read(cx).text().trim();
        text.find("://").is_some_and(|i| i > 0 && text.len() > i + 3)
    }

    fn connect(&mut self, cx: &mut Context<Self>) {
        if self.busy || !self.valid(cx) {
            return;
        }
        self.busy = true;
        self.error = None;
        let platform = Shared::get(cx).platform;
        let address = self.address.read(cx).text().trim().to_owned();
        let user = self.user.read(cx).text().trim().to_owned();
        let password = self.password.read(cx).text().to_owned();
        let (tx, rx) = futures::channel::oneshot::channel();
        spawn_worker("connect-server", move || {
            let _ = tx.send(platform.connect_server(&address, &user, &password));
        });
        cx.spawn(async move |this, cx| {
            let Ok(result) = rx.await else { return };
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(folder) => cx.emit(ConnectEvent::Connected(folder)),
                    Err(e) => this.error = Some(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// The address entered (remembered by the window for next time).
    pub fn address(&self, cx: &App) -> String {
        self.address.read(cx).text().trim().to_owned()
    }
}

impl Render for ConnectServer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = crate::theme::palette(Shared::get(cx).settings.theme, window);
        let label = |text: &'static str| div().mt(px(12.0)).mb(px(4.0)).child(t(text));
        let valid = self.valid(cx);
        let ok = if self.busy {
            controls::disabled_button("connect_ok", t("Connecting …"), p)
        } else if valid {
            widgets::primary_button("connect_ok", t("Connect"), p)
                .on_click(cx.listener(|this, _, _, cx| this.connect(cx)))
        } else {
            controls::disabled_button("connect_ok", t("Connect"), p)
        };
        let cancel = widgets::button("connect_cancel", t("Cancel"), p)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(ConnectEvent::Cancel)));
        let (status, color) = match (&self.error, valid) {
            (Some(e), _) => (e.clone(), controls::error_color(p)),
            (None, false) => {
                (t("Enter an address like smb://server/share or sftp://host/folder.").into(), p.text_secondary)
            }
            (None, true) => (String::new(), p.text_secondary),
        };
        let order: Vec<FocusHandle> =
            [&self.address, &self.user, &self.password].iter().map(|f| f.read(cx).focus_handle(cx)).collect();
        modal::dialog_frame(m::CONFIRM_WIDTH + 60.0, p)
            .id("connect_server")
            .on_key_down(cx.listener(move |_, e: &KeyDownEvent, window, cx| match e.keystroke.key.as_str() {
                "escape" => {
                    cx.stop_propagation();
                    cx.emit(ConnectEvent::Cancel);
                }
                "tab" => {
                    cx.stop_propagation();
                    cycle_focus(&order, e.keystroke.modifiers.shift, window, cx);
                }
                _ => {}
            }))
            .child(controls::heading(t("Connect to server"), m::FONT_HEADING))
            .child(label("Server address"))
            .child(widgets::text_field(&self.address, p, window, cx))
            .child(label("User name"))
            .child(widgets::text_field(&self.user, p, window, cx))
            .child(label("Password"))
            .child(widgets::text_field(&self.password, p, window, cx))
            .child(div().mt(px(8.0)).min_h(px(16.0)).text_size(px(m::FONT_SMALL)).text_color(color).child(status))
            .child(modal::button_row([ok.into_any_element(), cancel.into_any_element()]))
    }
}

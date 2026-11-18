//! "Connect to server …" on both systems: an address (`smb://server/share`, `\\server\share`, `davs://host/path`,
//! `sftp://`, `ftp://`, `ftps://`), optionally a user name and password, "Remember" and on Windows a drive letter.
//! The address is checked while typing; connecting runs on a worker (SMB and WebDAV: `Platform::connect_server`;
//! SFTP and FTP: filemar's own connection, `filemar_remote`); the dialog shows that it is busy and stays open with
//! the reason when it fails. An SSH server not known yet shows its host key, which the user accepts by connecting
//! again.
//! On success the window shows the share. filemar never stores the password: it goes to the system for this one
//! call; "Remember" keeps the address and user (Windows with a drive letter: a persistent connection).

use super::spawn_worker;
use crate::shared::Shared;
use crate::theme::metrics as m;
use crate::widgets::dropdown::{DropdownSlot, choice_entries, dropdown};
use crate::widgets::{self, InputEvent, TextInput, controls, modal};
use filemar_core::cloud::server::ServerAddress;
use filemar_core::i18n::t;
use filemar_core::tr_mark;
use filemar_platform::ConnectRequest;
use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    px,
};
use std::path::PathBuf;

pub enum ConnectEvent {
    Cancel,
    /// Connected: the share's folder; `remember` holds the address and user to keep in the settings.
    Connected {
        folder: PathBuf,
        remember: Option<(String, String)>,
    },
}

pub struct ConnectServer {
    address: Entity<TextInput>,
    user: Entity<TextInput>,
    password: Entity<TextInput>,
    remember: bool,
    /// Windows: the drive letter chosen (`None`: no letter).
    drive: Option<char>,
    letters: Vec<char>,
    menus: DropdownSlot,
    busy: bool,
    error: Option<String>,
    /// An SSH server's unknown host key (algorithm, fingerprint): connecting again accepts it.
    host_key: Option<(String, String)>,
}

impl EventEmitter<ConnectEvent> for ConnectServer {}

impl Focusable for ConnectServer {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        let empty = self.address.read(cx).text().is_empty();
        let field = if empty || self.user.read(cx).text().is_empty() { &self.address } else { &self.password };
        field.read(cx).focus_handle(cx)
    }
}

impl ConnectServer {
    /// Filled with `address` and `user` (the address connected last, or a remembered server).
    pub fn new(address: &str, user: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = |placeholder: &str, masked: bool, window: &mut Window, cx: &mut Context<Self>| {
            let placeholder = placeholder.to_owned();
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
                    this.host_key = None;
                    cx.notify();
                }
                _ => {}
            })
            .detach();
            input
        };
        let example = if Shared::get(cx).platform.capabilities().drive_letters {
            r"\\server\share"
        } else {
            "smb://server/share"
        };
        let address_field = field(example, false, window, cx);
        address_field.update(cx, |a, cx| {
            a.set_text(address, cx);
            a.select_all(cx);
        });
        let user_field = field(t("connect.optional"), false, window, cx);
        user_field.update(cx, |u, cx| u.set_text(user, cx));
        let password = field(t("connect.optional"), true, window, cx);
        let letters = Shared::get(cx).platform.free_drive_letters();
        Self {
            address: address_field,
            user: user_field,
            password,
            remember: !address.is_empty() && !user.is_empty(),
            drive: None,
            letters,
            menus: DropdownSlot::default(),
            busy: false,
            error: None,
            host_key: None,
        }
    }

    /// The parsed address, or why it cannot be connected here (a message).
    fn parsed(&self, cx: &App) -> Result<ServerAddress, String> {
        let address = ServerAddress::parse(self.address.read(cx).text()).map_err(|id| t(id).to_owned())?;
        let schemes = Shared::get(cx).platform.server_schemes();
        if address.remote("").is_none() && !schemes.contains(&address.scheme) {
            return Err(filemar_core::tf!("connect.scheme_not_here", address.scheme.name(), supported(schemes)));
        }
        Ok(address)
    }

    fn connect(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Ok(address) = self.parsed(cx) else { return };
        self.busy = true;
        self.error = None;
        if let Some(remote) = address.remote(self.user.read(cx).text().trim()) {
            self.connect_remote(remote, cx);
            return;
        }
        let platform = Shared::get(cx).platform;
        let typed = self.address.read(cx).text().trim().to_owned();
        let request = ConnectRequest {
            address,
            user: self.user.read(cx).text().trim().to_owned(),
            password: self.password.read(cx).text().to_owned(),
            drive: self.drive,
            remember: self.remember,
        };
        // A persistent drive mapping is remembered by Windows itself; everything else in the settings.
        let remember = (self.remember && self.drive.is_none()).then(|| (typed, request.user.clone()));
        let (tx, rx) = futures::channel::oneshot::channel();
        spawn_worker("connect-server", move || {
            let _ = tx.send(platform.connect_server(&request));
        });
        cx.spawn(async move |this, cx| {
            let Ok(result) = rx.await else { return };
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(folder) => cx.emit(ConnectEvent::Connected { folder, remember: remember.clone() }),
                    Err(e) => this.error = Some(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// SFTP / FTP: logs in with filemar's own connection and shows the address's folder (or where the login
    /// starts).
    fn connect_remote(&mut self, remote: filemar_core::remote::RemotePath, cx: &mut Context<Self>) {
        let password = self.password.read(cx).text().to_owned();
        let login = filemar_remote::Login {
            password: (!password.is_empty()).then_some(password),
            accept_host_key: self.host_key.take().map(|(_, fingerprint)| fingerprint),
        };
        let typed = self.address.read(cx).text().trim().to_owned();
        let remember = self.remember.then(|| (typed, self.user.read(cx).text().trim().to_owned()));
        let (tx, rx) = futures::channel::oneshot::channel();
        spawn_worker("connect-server", move || {
            let result =
                filemar_remote::hub().login(&remote.server, &login).and_then(|_| crate::app::start_folder(remote));
            let _ = tx.send(result);
        });
        cx.spawn(async move |this, cx| {
            let Ok(result) = rx.await else { return };
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(folder) => cx.emit(ConnectEvent::Connected { folder, remember: remember.clone() }),
                    Err(e) => match filemar_remote::problem(&e) {
                        Some(filemar_remote::Problem::UnknownHostKey { algorithm, fingerprint }) => {
                            this.host_key = Some((algorithm.clone(), fingerprint.clone()));
                        }
                        _ => this.error = Some(e.to_string()),
                    },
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

    /// The drive letter drop-down (Windows).
    fn drive_choice(&self, p: &'static crate::theme::Palette, cx: &mut Context<Self>) -> gpui::AnyElement {
        let mut options: Vec<(Option<char>, SharedString)> = vec![(None, t("connect.no_drive_letter").into())];
        options.extend(self.letters.iter().map(|&l| (Some(l), format!("{l}:").into())));
        let label = options.iter().find(|(v, _)| *v == self.drive).map(|(_, l)| l.clone()).unwrap_or_default();
        let (current, weak) = (self.drive, cx.weak_entity());
        dropdown(
            &self.menus.view(),
            "drive",
            label,
            160.0,
            p,
            |this: &mut Self| &mut this.menus,
            move |_| {
                let weak = weak.clone();
                choice_entries(&options, current, move |v, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.drive = v;
                        cx.notify();
                    });
                })
            },
            cx,
        )
    }
}

/// "SMB, WebDAV" as the user reads it.
fn supported(schemes: &[filemar_core::cloud::server::Scheme]) -> String {
    use filemar_core::cloud::server::Scheme;
    let mut names: Vec<&str> = Vec::new();
    for s in schemes {
        let name = match s {
            Scheme::Smb => "SMB",
            Scheme::Dav | Scheme::Davs => "WebDAV",
            Scheme::Sftp => "SFTP",
            Scheme::Ftp => "FTP",
            Scheme::Ftps => "FTPS",
        };
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names.join(", ")
}

impl Render for ConnectServer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = crate::theme::palette(Shared::get(cx).settings.theme, window);
        let label = |text: &'static str| div().mt(px(12.0)).mb(px(4.0)).child(t(text));
        let parsed = self.parsed(cx);
        let connect = if self.host_key.is_some() { t("connect.accept_and_connect") } else { t("connect.connect") };
        let ok = if self.busy {
            controls::disabled_button("connect_ok", t("connect.connecting"), p)
        } else if parsed.is_ok() {
            widgets::primary_button("connect_ok", connect, p).on_click(cx.listener(|this, _, _, cx| this.connect(cx)))
        } else {
            controls::disabled_button("connect_ok", t("connect.connect"), p)
        };
        let cancel = widgets::button("connect_cancel", t("common.cancel"), p)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(ConnectEvent::Cancel)));
        let mut schemes = Shared::get(cx).platform.server_schemes().to_vec();
        {
            use filemar_core::cloud::server::Scheme;
            schemes.extend([Scheme::Sftp, Scheme::Ftp, Scheme::Ftps]);
        }
        let schemes = supported(&schemes);
        let empty = self.address.read(cx).text().trim().is_empty();
        let (status, color) = match (&self.error, parsed) {
            (_, _) if self.host_key.is_some() => {
                let (algorithm, fingerprint) = self.host_key.clone().unwrap_or_default();
                (filemar_core::tf!("connect.unknown_host_key", algorithm, fingerprint), p.text)
            }
            (Some(e), _) => (e.clone(), controls::error_color(p)),
            (None, Err(_)) if empty => (filemar_core::tf!("connect.protocols", schemes), p.text_secondary),
            (None, Err(why)) => (why, p.text_secondary),
            (None, Ok(_)) => (filemar_core::tf!("connect.protocols", schemes), p.text_secondary),
        };
        let remember = widgets::checkbox("connect_remember", self.remember, t("connect.remember"), p).on_click(
            cx.listener(|this, _, _, cx| {
                this.remember = !this.remember;
                cx.notify();
            }),
        );
        let drives = Shared::get(cx).platform.capabilities().drive_letters;
        let mut frame = modal::dialog_frame(m::CONFIRM_WIDTH + 60.0, p)
            .id("connect_server")
            .on_key_down(cx.listener(|_, e: &KeyDownEvent, _, cx| {
                if e.keystroke.key == "escape" {
                    cx.stop_propagation();
                    cx.emit(ConnectEvent::Cancel);
                }
            }))
            .child(controls::heading(t("connect.connect_server"), m::FONT_HEADING))
            .child(label(tr_mark!("connect.server_address")))
            .child(widgets::text_field(&self.address, p, window, cx))
            .child(label(tr_mark!("connect.user_name")))
            .child(widgets::text_field(&self.user, p, window, cx))
            .child(label(tr_mark!("connect.password")))
            .child(widgets::text_field(&self.password, p, window, cx));
        if drives {
            frame = frame.child(label(tr_mark!("connect.drive_letter"))).child(self.drive_choice(p, cx));
        }
        frame
            .child(div().mt(px(12.0)).child(remember))
            .child(div().mt(px(8.0)).min_h(px(16.0)).text_size(px(m::FONT_SMALL)).text_color(color).child(status))
            .child(modal::button_row([ok.into_any_element(), cancel.into_any_element()]))
    }
}

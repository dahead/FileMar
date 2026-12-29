//! "Connect to server …" on both systems: an address (`smb://server/share`, `\\server\share`, `davs://host/path`,
//! `sftp://`, `ftp://`, `ftps://`), optionally a user name and password, "Remember" and on Windows a drive letter.
//! The address is checked while typing; connecting runs on a worker (SMB and WebDAV: `Network::connect_server`;
//! SFTP and FTP: filemar's own connection, `filemar_remote`); the dialog shows that it is busy and stays open with
//! the reason when it fails. An SSH server not known yet shows its host key, which the user accepts by connecting
//! again.
//! An SMB server without a share (`smb://server`) shows its shares to choose from; the chosen one goes into the
//! address and is connected with the same login.
//! On success the window shows the share. filemar never stores the password: it goes to the system for this one
//! call; "Remember" keeps the address and user (Windows with a drive letter: a persistent connection).

use crate::app_state::settings_store::SettingsStore;
use crate::widgets::dropdown::{DropdownSlot, dropdown, value_entries};
use crate::widgets::{self, InputEvent, TextInput, controls, modal};
use filemar_core::keys::Key;
use filemar_fs::path::{DriveLetter, Place};
use filemar_fs::server::Secret;
use filemar_fs::server::{AddressError, ConnectError, ConnectProblem, Connector, HostKeyFingerprint};
use filemar_fs::server::{ConnectTarget, Scheme, ServerAddress, ShareName, ShareServer, UserName};
use filemar_fs::transfer::IoFailure;
use filemar_i18n::t;
use filemar_i18n::tr_mark;
use filemar_platform::{ConnectRequest, Credentials, DriveMapping};
use filemar_ui_base::keys::Pressed;
use filemar_ui_base::theme::metrics as m;
use filemar_ui_base::theme::{Palette, Tone};
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement as _,
    IntoElement, KeyDownEvent, ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, div, px,
};

/// How high the list of a server's shares gets before it scrolls.
const SHARES_HEIGHT: f32 = 160.0;

/// A server to log in to: its address and the user given apart from it (`None`: the address's own, or none).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ServerLogin {
    pub(crate) address: ServerAddress,
    pub(crate) user: Option<UserName>,
}

/// What the dialog's fields start with.
pub(crate) enum Filled {
    /// The address typed the last time, as text: it may be unfinished.
    Typed(String),
    /// A server that needs a login, or a remembered one.
    Server(ServerLogin),
}

pub(crate) enum ConnectEvent {
    Cancel,
    /// Connected: the share's folder; `remember` holds the address and user to keep in the settings.
    Connected {
        folder: Place,
        remember: Option<ServerLogin>,
    },
}

pub(crate) struct ConnectServer {
    address: Entity<TextInput>,
    user: Entity<TextInput>,
    password: Entity<TextInput>,
    remember: bool,
    /// Windows: the drive letter chosen (`None`: no letter).
    drive: Option<DriveLetter>,
    /// Drive letters free for the share; `None` where the system has none.
    letters: Option<Vec<DriveLetter>>,
    menus: DropdownSlot<ConnectMenu>,
    busy: bool,
    error: Option<ConnectFailed>,
    /// The shares listed last.
    shares: Option<ListedShares>,
    /// An SSH server's unknown host key: connecting again accepts it.
    host_key: Option<HostKeyFingerprint>,
}

/// The disk shares `server` offers, sorted by name.
struct ListedShares {
    server: ShareServer,
    names: Vec<ShareName>,
}

impl ListedShares {
    fn new(server: ShareServer, mut names: Vec<ShareName>) -> ListedShares {
        names.retain(|name| !name.is_hidden());
        names.sort_by(|a, b| filemar_fs::listing::natural_cmp(a.as_str(), b.as_str()));
        ListedShares { server, names }
    }

    /// `target` is still this server or one of its shares.
    fn belong_to(&self, target: &ConnectTarget) -> bool {
        match target {
            ConnectTarget::Shares(server) => self.server == *server,
            ConnectTarget::Folder(address) => self.server.holds(address),
        }
    }
}

/// Why the last connect failed.
enum ConnectFailed {
    /// filemar's own connection (SFTP, FTP).
    Remote(ConnectError),
    /// The system's connection (SMB, WebDAV).
    System(IoFailure),
}

impl std::fmt::Display for ConnectFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConnectFailed::Remote(e) => e.fmt(f),
            ConnectFailed::System(e) => e.fmt(f),
        }
    }
}

/// Why the address entered cannot be connected here.
#[derive(Clone, Copy, Debug)]
enum AddressProblem {
    Invalid(AddressError),
    /// A scheme the system connects, but not this one.
    NotHere(Scheme),
}

impl AddressProblem {
    /// The problem as the dialog says it.
    fn text(self) -> String {
        match self {
            AddressProblem::Invalid(e) => e.to_string(),
            AddressProblem::NotHere(scheme) => {
                let schemes = filemar_platform::current().network().server_schemes();
                filemar_i18n::tf!("connect.scheme_not_here", scheme.name(), supported(schemes.iter().copied()))
            }
        }
    }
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
    /// Its fields start with `filled` (the address connected last, or a server's address and user).
    pub(crate) fn new(filled: &Filled, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (address, user) = match filled {
            Filled::Typed(address) => (address.clone(), None),
            Filled::Server(login) => (login.address.to_string(), login.user.as_ref()),
        };
        let field = |placeholder: &str, masked: bool, window: &mut Window, cx: &mut Context<Self>| {
            let placeholder = placeholder.to_owned();
            let input = cx.new(|cx| {
                let mut input = TextInput::new(window, cx).on_layer(modal::layer()).with_placeholder(placeholder);
                input.options_mut().masked = masked;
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
        let platform = filemar_platform::current();
        let letters = platform.network().free_drive_letters();
        let address_field = field(platform.capabilities().os.share_example(), false, window, cx);
        address_field.update(cx, |a, cx| {
            a.set_text(address, cx);
            a.select_all(cx);
        });
        let user_field = field(t("connect.optional"), false, window, cx);
        user_field.update(cx, |u, cx| u.set_text(user.map_or("", UserName::as_str), cx));
        let password = field(t("connect.optional"), true, window, cx);
        Self {
            address: address_field,
            user: user_field,
            password,
            // A server that comes with its user was remembered.
            remember: user.is_some(),
            drive: None,
            letters,
            menus: DropdownSlot::default(),
            busy: false,
            error: None,
            shares: None,
            host_key: None,
        }
    }

    /// What the address names, or why it cannot be connected here.
    fn parsed(&self, cx: &App) -> Result<ConnectTarget, AddressProblem> {
        let target = ConnectTarget::parse(self.address.read(cx).text()).map_err(AddressProblem::Invalid)?;
        let network = filemar_platform::current().network();
        let address = match &target {
            ConnectTarget::Folder(address) => address,
            ConnectTarget::Shares(_) if network.share_lists().is_some() => return Ok(target),
            ConnectTarget::Shares(_) => return Err(AddressProblem::Invalid(AddressError::NeedsShare)),
        };
        let scheme = address.server.scheme;
        match scheme.connector() {
            Connector::Filemar(_) => Ok(target),
            Connector::System if network.server_schemes().contains(&scheme) => Ok(target),
            Connector::System => Err(AddressProblem::NotHere(scheme)),
        }
    }

    fn connect(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Ok(target) = self.parsed(cx) else { return };
        self.busy = true;
        self.error = None;
        let address = match target {
            ConnectTarget::Folder(address) => address,
            ConnectTarget::Shares(server) => return self.list_shares(server, cx),
        };
        if let Some(remote) = address.remote(self.typed_user(cx)) {
            self.connect_remote(remote, cx);
            return;
        }
        let platform = filemar_platform::current();
        let remembered = address.clone();
        let request = ConnectRequest {
            address,
            credentials: self.credentials(cx),
            drive: self.drive.map(|letter| DriveMapping { letter, persistent: self.remember }),
        };
        // A persistent drive mapping is remembered by Windows itself; everything else in the settings.
        let remember = (self.remember && self.drive.is_none())
            .then(|| ServerLogin { address: remembered, user: self.typed_user(cx) });
        let work = move || platform.network().connect_server(&request);
        filemar_ui_base::worker::run(cx, "connect-server", work, move |this, result, cx| {
            let Some(result) = result else { return };
            this.busy = false;
            match result {
                Ok(folder) => {
                    cx.emit(ConnectEvent::Connected { folder: Place::Folder(folder), remember: remember.clone() })
                }
                Err(e) => this.error = Some(ConnectFailed::System(e.into())),
            }
            cx.notify();
        });
        cx.notify();
    }

    /// Asks `server` for its shares, which the dialog then shows.
    fn list_shares(&mut self, server: ShareServer, cx: &mut Context<Self>) {
        let credentials = self.credentials(cx);
        let asked = server.clone();
        let work = move || match filemar_platform::current().network().share_lists() {
            Some(lists) => lists.share_names(&asked, &credentials),
            None => Err(filemar_platform::unsupported()),
        };
        filemar_ui_base::worker::run(cx, "list-shares", work, move |this, result, cx| {
            let Some(result) = result else { return };
            this.busy = false;
            match result {
                Ok(names) => this.shares = Some(ListedShares::new(server, names)),
                Err(e) => this.error = Some(ConnectFailed::System(e.into())),
            }
            cx.notify();
        });
        cx.notify();
    }

    /// Connects a share from the list; its address stays in the field, so a login it needs can be added.
    fn choose_share(&mut self, share: &ServerAddress, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.address.update(cx, |field, cx| field.set_text(share.to_string(), cx));
        self.connect(cx);
    }

    /// The listed shares, as long as the address is still their server's.
    fn share_list(&self, target: &ConnectTarget, p: &'static Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let shares = self.shares.as_ref().filter(|shares| shares.belong_to(target))?;
        if shares.names.is_empty() {
            return Some(div().text_color(p.text_secondary).child(t("connect.no_shares")).into_any_element());
        }
        let rows = shares.names.iter().enumerate().map(|(i, name)| {
            let address = shares.server.share(name);
            widgets::button(("connect_share", i), name.to_string(), p)
                .on_click(cx.listener(move |this, _, _, cx| this.choose_share(&address, cx)))
        });
        let list = div().id("connect_shares").flex().flex_wrap().gap(px(m::SETTINGS_SPACE_S));
        Some(list.max_h(px(SHARES_HEIGHT)).overflow_y_scroll().children(rows).into_any_element())
    }

    /// SFTP / FTP: logs in with filemar's own connection and shows the address's folder (or where the login
    /// starts).
    fn connect_remote(&mut self, remote: filemar_fs::server::RemotePath, cx: &mut Context<Self>) {
        let login = filemar_remote::Login {
            password: Secret::typed(self.password.read(cx).text()),
            accept_host_key: self.host_key.take(),
        };
        let user = self.typed_user(cx);
        let remember = self.remember.then(|| ServerLogin { address: remote.clone().into(), user });
        let work = move || -> Result<Place, ConnectError> {
            filemar_remote::hub().login(&remote.server, &login)?;
            Ok(crate::remote_files::start_folder(remote)?)
        };
        filemar_ui_base::worker::run(cx, "connect-server", work, move |this, result, cx| {
            let Some(result) = result else { return };
            this.busy = false;
            match result {
                Ok(folder) => cx.emit(ConnectEvent::Connected { folder, remember: remember.clone() }),
                Err(ConnectError::NeedsUser(ConnectProblem::UnknownHostKey(key))) => this.host_key = Some(key),
                Err(e) => this.error = Some(ConnectFailed::Remote(e)),
            }
            cx.notify();
        });
        cx.notify();
    }

    /// The login typed apart from the address.
    fn credentials(&self, cx: &App) -> Credentials {
        Credentials::of(self.typed_user(cx), Secret::typed(self.password.read(cx).text()))
    }

    /// The user typed apart from the address (`None`: the field is empty).
    fn typed_user(&self, cx: &App) -> Option<UserName> {
        UserName::new(self.user.read(cx).text().trim())
    }

    /// The address entered (remembered by the window for next time).
    pub(crate) fn address(&self, cx: &App) -> String {
        self.address.read(cx).text().trim().to_owned()
    }

    /// The drive letter drop-down (Windows).
    fn drive_choice(&self, p: &'static filemar_ui_base::theme::Palette, cx: &mut Context<Self>) -> gpui::AnyElement {
        let letters: Vec<Option<DriveLetter>> =
            std::iter::once(None).chain(self.letters.iter().flatten().copied().map(Some)).collect();
        let (current, weak) = (self.drive, cx.weak_entity());
        dropdown(
            &self.menus.view(),
            ConnectMenu::Drive,
            drive_label(current),
            160.0,
            p,
            |this: &mut Self| &mut this.menus,
            move |_| {
                let weak = weak.clone();
                value_entries(
                    letters.iter().copied(),
                    |&l| drive_label(l),
                    &current,
                    move |v, _, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.drive = v;
                            cx.notify();
                        });
                    },
                )
            },
            cx,
        )
    }
}

/// The drop-downs of the connect dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ConnectMenu {
    Drive,
}

impl From<ConnectMenu> for gpui::ElementId {
    fn from(menu: ConnectMenu) -> Self {
        match menu {
            ConnectMenu::Drive => "drive".into(),
        }
    }
}

/// A drive letter as the drop-down shows it (`None`: no letter).
fn drive_label(letter: Option<DriveLetter>) -> SharedString {
    match letter {
        Some(l) => l.to_string().into(),
        None => t("connect.no_drive_letter").into(),
    }
}

/// "SMB, WebDAV" as the user reads it.
fn supported(schemes: impl IntoIterator<Item = Scheme>) -> String {
    let mut names: Vec<&str> = Vec::new();
    for name in schemes.into_iter().map(Scheme::protocol_name) {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names.join(", ")
}

impl Render for ConnectServer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = filemar_ui_base::theme::palette(SettingsStore::read(cx).appearance.theme, window, cx);
        let label = |text: &'static str| div().mt(px(12.0)).mb(px(4.0)).child(t(text));
        let parsed = self.parsed(cx);
        let connect = match &parsed {
            Ok(ConnectTarget::Shares(_)) => t("connect.show_shares"),
            _ if self.host_key.is_some() => t("connect.accept_and_connect"),
            _ => t("connect.connect"),
        };
        let shares = parsed.as_ref().ok().and_then(|target| self.share_list(target, p, cx));
        let ok = if self.busy {
            controls::disabled_button("connect_ok", t("connect.connecting"), p)
        } else if parsed.is_ok() {
            widgets::primary_button("connect_ok", connect, p).on_click(cx.listener(|this, _, _, cx| this.connect(cx)))
        } else {
            controls::disabled_button("connect_ok", t("connect.connect"), p)
        };
        let cancel = widgets::button("connect_cancel", t("common.cancel"), p)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(ConnectEvent::Cancel)));
        // The system's schemes, and those filemar connects itself.
        let own = Scheme::ALL.into_iter().filter(|s| matches!(s.connector(), Connector::Filemar(_)));
        let schemes = supported(filemar_platform::current().network().server_schemes().iter().copied().chain(own));
        let empty = self.address.read(cx).text().trim().is_empty();
        let (status, color) = match (&self.host_key, &self.error, parsed) {
            (Some(key), _, _) => (filemar_i18n::tf!("connect.unknown_host_key", key.algorithm(), key), p.text),
            (None, Some(e), _) => (e.to_string(), Tone::Error.color(p)),
            (None, None, Err(_)) if empty => (filemar_i18n::tf!("connect.protocols", schemes), p.text_secondary),
            (None, None, Err(why)) => (why.text(), p.text_secondary),
            (None, None, Ok(_)) => (filemar_i18n::tf!("connect.protocols", schemes), p.text_secondary),
        };
        let remember = widgets::checkbox("connect_remember", self.remember, t("connect.remember"), p).on_click(
            cx.listener(|this, _, _, cx| {
                this.remember = !this.remember;
                cx.notify();
            }),
        );
        let drives = self.letters.is_some();
        let mut frame = modal::dialog_frame(m::CONFIRM_WIDTH + 60.0, p, cx)
            .id("connect_server")
            .on_key_down(cx.listener(|_, e: &KeyDownEvent, _, cx| {
                if Key::of(&e.keystroke) == Some(Key::Escape) {
                    cx.stop_propagation();
                    cx.emit(ConnectEvent::Cancel);
                }
            }))
            .child(controls::heading(t("connect.connect_server"), m::FONT_HEADING, p))
            .child(label(tr_mark!("connect.server_address")))
            .child(widgets::text_field(&self.address, p, window, cx))
            .children(shares.map(|list| div().child(label(tr_mark!("connect.shares"))).child(list)))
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
            .child(modal::button_row([ok.into_any_element(), cancel.into_any_element()], p))
    }
}

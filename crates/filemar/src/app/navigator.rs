//! The window part for the navigation bar: the breadcrumbs' and the address field's state ([`NavBar`]), holding
//! back or forward for their history menus, and the commands Back, Forward, Parent folder, Enter address, Paste and
//! go and Recent folders, the bar's actions and the history menus, typing an address with its completion and notes,
//! going to typed or pasted paths and the breadcrumbs' subfolder picker. Going
//! itself is the workspace's (it changes the tabs): the navigator asks for it with requests.

use super::Root;
use super::navigator;
use super::part::{CommandTarget, MenuRequest, WinCx, WinRead, WindowRequest};
use super::workspace;
use crate::app_state::session_store::SessionStore;
use crate::commands::Cmd;
use crate::nav::{Edit, NavAction, NavBar};
use crate::widgets::{InputEvent, TextInput};
use filemar_core::navigation::{HistoryDirection, HistoryStep};
use filemar_fs::path::Place;
use filemar_i18n::t;
use filemar_ui_base::place_label::PlaceLabel as _;
use filemar_ui_base::theme::metrics as m;
use gpui::{App, AppContext as _, Context, Pixels, Point, Window};
use gpui_popup_menu::{MenuEntry, MenuItem, MenuSize};

/// Entries shown in the history and recent folders menus.
const MENU_FOLDERS: usize = 15;

/// How a history menu was opened: by a right click, or by holding the button (releasing over an entry chooses it).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum MenuOpened {
    ByClick,
    ByHold,
}

#[derive(Default)]
pub(super) struct Navigator {
    pub(super) bar: NavBar,
}

impl Navigator {
    /// Turns the address bar into a text field with the whole path selected (not while the bars are hidden).
    pub(super) fn begin_edit(&mut self, wcx: &mut WinCx<'_, '_>) {
        if !wcx.read.bar_mode().tool_bars() {
            return;
        }
        let path = wcx.read.tabs().strip().active_tab().place().typed_text().into_owned();
        let window = &mut *wcx.window;
        let input = wcx.cx.new(|cx| {
            let mut input = TextInput::new(window, cx).with_placeholder(t("nav.type_path_e_g"));
            input.options_mut().forward_keys = true;
            input.options_mut().owner_pastes = true;
            input.set_text(path, cx);
            input.select_all(cx);
            input
        });
        let subscription = wcx.cx.subscribe_in(&input, window, move |root, _, e: &InputEvent, window, cx| {
            root.with_part(navigator::at, window, cx, |n, wcx| n.address_event(e, wcx))
        });
        let focus = gpui::Focusable::focus_handle(input.read(wcx.cx), wcx.cx);
        window.focus(&focus, wcx.cx);
        self.bar.start_edit(Edit::new(input, subscription));
        wcx.request(WindowRequest::Notify);
    }

    /// The back or forward button is pressed: held for `metrics::LONG_PRESS`, it opens its history menu below the
    /// bar at `x` (the release then is no click, and releasing over an entry chooses it).
    pub(super) fn hold_start(
        &mut self,
        direction: HistoryDirection,
        x: Pixels,
        window: &mut Window,
        cx: &mut Context<Root>,
    ) {
        let at =
            gpui::point(x - gpui::px(8.0), gpui::px(super::title_bar::height_in(window, cx) + m::NAV_BAR_HEIGHT - 4.0));
        self.bar.start_hold(cx.spawn_in(window, async move |root, cx| {
            cx.background_executor().timer(m::LONG_PRESS).await;
            let _ = root.update_in(cx, |root, window, cx| {
                root.with_part(navigator::at, window, cx, |n, wcx| {
                    n.bar.hold_fired();
                    Self::history_menu(direction, at, MenuOpened::ByHold, wcx);
                });
            });
        }));
    }

    /// The press on back or forward ended before its history menu opened.
    pub(super) fn hold_end(&mut self) {
        self.bar.end_hold();
    }

    /// Recent folders: the folders visited last (not the shown one) as a popup menu at `at`; middle click opens one in
    /// a new tab.
    pub(super) fn recent_menu(at: Point<Pixels>, wcx: &mut WinCx<'_, '_>) {
        let case = filemar_platform::current().path_case();
        let current = wcx.read.tabs().strip().active_tab().place();
        let recent: Vec<Place> =
            SessionStore::read(wcx.cx).recent_folders.menu(Some(current), MENU_FOLDERS, case).cloned().collect();
        let weak = wcx.cx.weak_entity();
        let saved = &crate::app_state::settings_store::SettingsStore::read(wcx.cx).search.saved_searches;
        let mut entries = vec![MenuItem::note(t("common.recent_folders")).into()];
        if recent.is_empty() {
            entries.push(MenuItem::note(t("nav.no_other_folders_visited")).into());
        }
        entries.push(MenuEntry::Separator);
        for place in recent {
            let (go, new_tab) = (weak.clone(), weak.clone());
            let label = place.address(saved).into_owned();
            let (a, b) = (place.clone(), place);
            entries.push(
                MenuItem::new(label, move |window, cx| {
                    let _ = go.update(cx, |root, cx| Self::act(root, NavAction::Go(a.clone()), window, cx));
                })
                .on_middle(move |window, cx| {
                    let _ = new_tab.update(cx, |root, cx| Self::act(root, NavAction::GoNewTab(b.clone()), window, cx));
                })
                .into(),
            );
        }
        let size = MenuSize { width: gpui::px(320.0), max_height: Some(gpui::px(480.0)) };
        wcx.request(WindowRequest::Menu(MenuRequest::Entries(entries, at, Some(size))));
    }

    /// A navigation bar action: going back, forward, up or somewhere, reading the folder again; then the list takes
    /// the keyboard.
    pub(super) fn nav_action(action: NavAction, wcx: &mut WinCx<'_, '_>) {
        match action {
            NavAction::History(direction, steps) => {
                wcx.later(workspace::at, move |w, wcx| w.history_jump(direction, steps, wcx))
            }
            NavAction::Up => {
                if let Some(pane) = wcx.read.active_pane() {
                    pane.update(wcx.cx, |p, cx| p.go_up(cx));
                }
            }
            NavAction::Refresh => {
                if let Some(list) = wcx.read.active_list() {
                    list.update(wcx.cx, |l, cx| l.refresh(cx));
                }
            }
            NavAction::Go(place) => wcx.later(workspace::at, move |w, wcx| w.go(place, wcx)),
            NavAction::GoNewTab(place) => wcx.later(workspace::at, move |w, wcx| w.open_in_new_tab(place, wcx)),
        }
        wcx.request(WindowRequest::FocusList);
        wcx.request(WindowRequest::Notify);
    }

    /// [`Navigator::nav_action`] from a widget's handler.
    pub(super) fn act(root: &mut Root, action: NavAction, window: &mut Window, cx: &mut Context<Root>) {
        root.with_part(navigator::at, window, cx, |_, wcx| Self::nav_action(action, wcx));
    }

    /// The history menu of the back or forward button: the nearest step (a folder, or a search) first; opened by holding the button,
    /// releasing over an entry chooses it.
    pub(super) fn history_menu(
        direction: HistoryDirection,
        at: Point<Pixels>,
        opened: MenuOpened,
        wcx: &mut WinCx<'_, '_>,
    ) {
        let history = wcx.read.tabs().strip().active_tab().history();
        let weak = wcx.cx.weak_entity();
        let saved = &crate::app_state::settings_store::SettingsStore::read(wcx.cx).search.saved_searches;
        let entries: Vec<MenuEntry> = history
            .nearest(direction)
            .take(MENU_FOLDERS)
            .enumerate()
            .map(|(k, step)| {
                let weak = weak.clone();
                // A search's step names its text; the detail is the folder it searched below.
                let place = step.place();
                let label = match step {
                    HistoryStep::Place(place) => place.label(saved).into_owned(),
                    HistoryStep::Search(search) => filemar_i18n::tf!("find.history_search", search.query),
                };
                MenuItem::new(label, move |window, cx| {
                    let _ =
                        weak.update(cx, |root, cx| Self::act(root, NavAction::History(direction, k + 1), window, cx));
                })
                .detail(place.address(saved).into_owned())
                .into()
            })
            .collect();
        if entries.is_empty() {
            return;
        }
        wcx.request(WindowRequest::Menu(MenuRequest::Entries(entries, at, None)));
        if opened == MenuOpened::ByHold {
            wcx.request(WindowRequest::Menu(MenuRequest::ChooseOnRelease));
        }
    }

    /// The press on back or forward opened its history menu: its click is swallowed (once).
    pub(super) fn hold_consumed(&mut self) -> bool {
        self.bar.take_held()
    }
}

impl CommandTarget for Navigator {
    fn run(&mut self, cmd: Cmd, wcx: &mut WinCx<'_, '_>) {
        match cmd {
            Cmd::Back => wcx.later(workspace::at, |w, wcx| w.history_jump(HistoryDirection::Back, 1, wcx)),
            Cmd::Forward => wcx.later(workspace::at, |w, wcx| w.history_jump(HistoryDirection::Forward, 1, wcx)),
            Cmd::ParentFolder => {
                if let Some(pane) = wcx.read.active_pane() {
                    pane.update(wcx.cx, |p, cx| p.go_up(cx));
                }
            }
            Cmd::EnterAddress => self.begin_edit(wcx),
            Cmd::PasteAndGo => self.paste_and_go(wcx),
            Cmd::RecentFolders => {
                let x = f32::from(wcx.window.viewport_size().width) - 340.0;
                let bottom = super::title_bar::height_in(wcx.window, wcx.cx) + m::NAV_BAR_HEIGHT - 4.0;
                Self::recent_menu(gpui::point(gpui::px(x.max(0.0)), gpui::px(bottom)), wcx);
            }
            _ => return,
        }
        wcx.request(WindowRequest::Notify);
    }

    fn enabled(&self, cmd: Cmd, read: WinRead<'_>, _: &App) -> Option<bool> {
        let tab = read.tabs().strip().active_tab();
        match cmd {
            Cmd::Back => Some(tab.history().has_back()),
            Cmd::Forward => Some(tab.history().has_forward()),
            Cmd::ParentFolder => Some(tab.place().parent(true).is_some()),
            _ => None,
        }
    }

    fn checked(&self, _: Cmd, _: WinRead<'_>, _: &App) -> Option<bool> {
        None
    }
}

super::part::part_at!(
    /// The navigator part, for [`Root::with_part`].
    at: Navigator = navigator
);

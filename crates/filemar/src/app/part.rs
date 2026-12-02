//! How the window calls into its parts. A part is a plain struct the window owns; every call into one (a command,
//! a key, an event, a worker's result) goes through [`Root::with_part`], which hands the part a [`WinCx`] (the
//! window, the context, read access to the rest of the window and a queue of [`WindowRequest`]s) and runs the queued
//! requests after the part returns, in order. A part never reaches into a sibling: what it needs of the window
//! besides itself it reads through [`WinRead`] or asks for with a request.

use super::Root;
use super::command_state::CommandStates;
use super::dialog;
use super::dialog::Ask;
use super::frame;
pub(super) use super::menu_request::MenuRequest;
use super::nav_pane;
use super::nav_pane::NavPane;
use super::tool_cycle;
use super::toolbar::Cycle;
use super::window_link::WindowLink;
use super::workspace::Workspace;
use crate::app_state::settings_store::SettingsStore;
use crate::commands::Cmd;
use crate::list::{FileList, ListPane};
use crate::sidebar::Row;
use crate::tabs::Tabs;
use crate::tabs::menu::BarAction;
use crate::window_list::TabBundle;
use filemar_core::session::WindowGeometry;
use filemar_core::session::WindowId;
use filemar_view::item_targets::Targets;
use gpui::{App, Context, Entity, Window};
use std::path::PathBuf;

/// What every read of the window holds that no part lends out: copied from the window before a part is lent, so
/// every accessor gives all of it.
#[derive(Clone, Copy)]
pub(super) struct WinFacts {
    tab_only: bool,
    popup_open: bool,
    /// The window's geometry and the navigation pane's width (for the window's session).
    layout: (WindowGeometry, f32),
}

/// What a part may read of the window besides itself: the tabs (the active tab and its list), the window's session
/// id, the navigation pane's row an item command acts on while it runs from the pane, and the [`WinFacts`]. A part
/// that holds one of the borrowed fields itself reads its own instead (the workspace its tabs, the window link its
/// id, the navigation pane its row).
#[derive(Clone, Copy)]
pub(super) struct WinRead<'a> {
    /// `None` only in the workspace's own calls: it reads its own tabs.
    tabs: Option<&'a Tabs>,
    id: &'a WindowId,
    pane: Option<&'a Row>,
    facts: WinFacts,
}

/// A part's accessor for [`Root::with_part`] that lends `root.<field path>` beside the window's complete read:
/// `part_at!(/// doc \n at: Part = bars.status);`.
macro_rules! part_at {
    ($(#[$doc:meta])* $name:ident: $part:ty = $($field:ident).+) => {
        $(#[$doc])*
        pub(super) fn $name(root: &mut $crate::app::Root) -> (&mut $part, $crate::app::part::WinRead<'_>) {
            let facts = root.facts();
            let read = $crate::app::part::WinRead::of(&root.workspace, &root.link, root.panes.pane(), facts);
            (&mut root.$($field).+, read)
        }
    };
}
pub(super) use part_at;

impl<'a> WinRead<'a> {
    /// A read with the borrowed fields given one by one (for the parts that hold one of them).
    pub(super) fn new(tabs: Option<&'a Tabs>, id: &'a WindowId, pane: Option<&'a Row>, facts: WinFacts) -> Self {
        Self { tabs, id, pane, facts }
    }

    /// What a part reads from the window's other parts (the fields its accessor does not lend out).
    pub(super) fn of(workspace: &'a Workspace, link: &'a WindowLink, pane: &'a NavPane, facts: WinFacts) -> Self {
        Self::new(Some(&workspace.tabs), link.id(), pane.pane_target(), facts)
    }

    /// The window's geometry and the navigation pane's width.
    pub(super) fn layout(&self) -> (WindowGeometry, f32) {
        self.facts.layout
    }

    /// The window's tabs as saved (session, tab sessions), with their shells.
    pub(super) fn live_bundle(&self, cx: &App) -> TabBundle {
        super::workspace::live_bundle(self.tabs(), cx)
    }

    /// Whether a popup menu is open.
    pub(super) fn popup_open(&self) -> bool {
        self.facts.popup_open
    }

    /// The navigation pane's row an item command acts on while it runs from the pane.
    pub(super) fn pane_row(&self) -> Option<&'a Row> {
        self.pane
    }

    /// The folders that open in new tabs or windows: the row's folder, or the list's target folders.
    pub(super) fn target_folders(&self, cx: &App) -> Vec<PathBuf> {
        super::items::target_folders(self.pane, self.active_pane(), cx)
    }

    /// The pane of the list an item command acts on: none while it runs from the navigation pane, else the active
    /// list's.
    pub(super) fn target_pane(&self) -> Option<Entity<ListPane>> {
        if self.pane.is_some() { None } else { self.active_pane() }
    }

    /// The other half's folder in a split view (when it can take items).
    pub(super) fn other_half_folder(&self) -> Option<PathBuf> {
        let tabs = self.tabs?;
        let other = tabs.other_half()?;
        tabs.strip().tabs()[other].drop_folder()
    }

    /// The items an item command acts on: the pane's row while the command runs from the pane, else the active
    /// list's targets (its selection, or what its view picked; `None` without a list).
    pub(super) fn targets(&self, cx: &App) -> Option<Targets> {
        super::items::targets(self.pane, self.active_pane(), cx)
    }

    /// The window's session id.
    pub(super) fn id(&self) -> &'a WindowId {
        self.id
    }

    /// Full screen with the current tab only: the bars are hidden.
    pub(super) fn tab_only(&self) -> bool {
        self.facts.tab_only
    }

    /// Whether the command bar is shown (not for a shell tab or the jobs view, nor without bars).
    pub(super) fn command_bar_shown(&self, cx: &App) -> bool {
        let Some(tabs) = self.tabs else { return false };
        let tab = tabs.strip().active_tab();
        !self.facts.tab_only
            && !tab.terms().shell_tab()
            && !tab.is_jobs()
            && SettingsStore::read(cx).layout.show_command_bar
    }

    /// The window's tabs; not for the workspace, which reads its own (a call from there is a bug).
    pub(super) fn tabs(&self) -> &'a Tabs {
        self.tabs.expect("the workspace reads its own tabs")
    }

    /// Every list's pane in the window.
    pub(super) fn all_panes(&self) -> Vec<Entity<ListPane>> {
        self.tabs
            .into_iter()
            .flat_map(|t| t.strip().tabs().iter().filter_map(|t| t.content().pane().cloned()))
            .collect()
    }

    /// Every list of the window (each half of a split view is a tab).
    pub(super) fn all_lists(&self) -> Vec<Entity<FileList>> {
        self.tabs
            .into_iter()
            .flat_map(|t| t.strip().tabs().iter().filter_map(|t| t.content().list().cloned()))
            .collect()
    }

    /// The lists shown: the active tab's and the other half's of a split view.
    pub(super) fn shown_lists(&self) -> impl Iterator<Item = Entity<FileList>> + 'a {
        self.tabs.into_iter().flat_map(Tabs::shown_lists).cloned()
    }

    /// The active tab's list's pane, the door for calls that may reach the views.
    pub(super) fn active_pane(&self) -> Option<Entity<ListPane>> {
        self.tabs.and_then(|t| t.strip().active_tab().content().pane().cloned())
    }

    /// The active tab's file list (none for the jobs view or a shell tab).
    pub(super) fn active_list(&self) -> Option<Entity<FileList>> {
        self.tabs.and_then(|t| t.strip().active_tab().content().list().cloned())
    }
}

/// A part's accessor for [`Root::with_part`]: lends the part out beside what it may read of the rest of the window.
pub(super) type PartAt<P> = for<'r> fn(&'r mut Root) -> (&'r mut P, WinRead<'r>);

/// A call into a part made after the calling part returned ([`WinCx::later`], `WindowRequest::Call`).
pub(super) type Deferred = Box<dyn FnOnce(&mut Root, &mut Window, &mut Context<Root>)>;

/// What a part asks of the window; done after the part returned, in the order asked.
pub(super) enum WindowRequest {
    /// Show a dialog whose answers go to the part that asked (`dialog::Ask`).
    Dialog(Ask),
    /// Close the open dialog; the list gets the keyboard back.
    CloseDialog,
    /// Run a command as if it came from a menu.
    Run(Cmd),
    /// Draw the window again.
    Notify,
    /// Open a popup menu, or a step of the open one.
    Menu(MenuRequest),
    /// Give the active list (or the jobs view) the keyboard.
    FocusList,
    /// The same, unless a popup menu is open (it has the keyboard).
    FocusListUnlessPopup,
    /// Run a command on the navigation pane's row instead of the list's selection.
    RunOnRow(Cmd, Row),
    /// Call into a part once the calling part returned ([`WinCx::later`]).
    Call(Deferred),
    /// Show a message in the status bar for a few seconds (`true`: an error).
    Message(String, bool),
    /// One step through the choices of the command bar's Sort, Group by or View button (`true`: forward).
    Cycle(Cycle, bool),
    /// Give the window's own focus handle the keyboard (the menu bar's keys arrive at the window's key handler).
    FocusMenuBar,
    /// Move the keyboard to the next (`true`) or previous shown pane.
    CycleFocus(bool),
    /// The window under a tab drag outside the bar, which shows the gap where the tabs would land (with its x and the
    /// number of tabs; `None`: no window there).
    HoverTarget(Option<(gpui::WindowHandle<Root>, f32, usize)>),
    /// Forget the window under the tab drag without telling it (the tabs landed).
    ForgetHoverTarget,
    /// The tab drag ended: no window shows its gap any more.
    ClearHoverTarget,
    /// Close the window without asking (its tabs went to another window).
    RemoveWindow,
    /// Do what the tab bar's model asks of the window after a tab command (close it, move tabs, name a group).
    BarActions(Vec<BarAction>),
}

/// A part's context for one call: the window, the window's context, what the part may read besides itself, and the
/// requests it makes.
pub(super) struct WinCx<'a, 'w> {
    pub(super) read: WinRead<'a>,
    pub(super) window: &'a mut Window,
    pub(super) cx: &'a mut Context<'w, Root>,
    requests: Vec<WindowRequest>,
}

impl WinCx<'_, '_> {
    pub(super) fn request(&mut self, request: WindowRequest) {
        self.requests.push(request);
    }

    /// Calls `f` on the part `at` gives once the calling part returned, through [`Root::with_part`] (at the same
    /// point among the requests as a request asked here).
    pub(super) fn later<P: ?Sized + 'static>(
        &mut self,
        at: PartAt<P>,
        f: impl FnOnce(&mut P, &mut WinCx<'_, '_>) + 'static,
    ) {
        self.request(WindowRequest::Call(Box::new(move |root, window, cx| root.with_part(at, window, cx, f))));
    }
}

/// A part that owns commands (the command table's owner column names it).
pub(super) trait CommandTarget {
    /// Runs `cmd`; only called for commands this part owns, once they are enabled.
    fn run(&mut self, cmd: Cmd, wcx: &mut WinCx<'_, '_>);
    /// Whether `cmd` can run now; `None`: not decided here (the window's rules apply).
    fn enabled(&self, cmd: Cmd, read: WinRead<'_>, cx: &App) -> Option<bool>;
    /// Whether a toggle or choice is on (a check mark); `None`: none here.
    fn checked(&self, cmd: Cmd, read: WinRead<'_>, cx: &App) -> Option<bool>;
}

impl Root {
    /// What a part may read of the window, for the window's own reads (a part's accessor builds it from the fields
    /// it does not lend out).
    pub(super) fn win_read(&self) -> WinRead<'_> {
        WinRead::of(&self.workspace, &self.link, self.panes.pane(), self.facts())
    }

    /// What every read of the window holds besides the borrowed parts; taken before an accessor lends a part out.
    pub(super) fn facts(&self) -> WinFacts {
        WinFacts {
            tab_only: self.bars.frame().tab_only(),
            popup_open: self.bars.menus().popup_open(),
            layout: (self.bars.frame().geometry(), self.panes.pane().sidebar_width()),
        }
    }

    /// Calls `f` on the part `at` gives (with what the part may read), then runs the requests it made, in order.
    pub(super) fn with_part<P: ?Sized, R>(
        &mut self,
        at: PartAt<P>,
        window: &mut Window,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut P, &mut WinCx<'_, '_>) -> R,
    ) -> R {
        let (part, read) = at(self);
        let mut wcx = WinCx { read, window, cx, requests: Vec::new() };
        let out = f(part, &mut wcx);
        let requests = wcx.requests;
        self.run_requests(requests, window, cx);
        out
    }

    /// Does what a part would ask for, from the window's own code or a widget's handler.
    pub(super) fn ask(&mut self, request: WindowRequest, window: &mut Window, cx: &mut Context<Self>) {
        self.run_requests(vec![request], window, cx);
    }

    /// Runs the requests a part made, in order (not generic, so a request may call into a part again).
    fn run_requests(&mut self, requests: Vec<WindowRequest>, window: &mut Window, cx: &mut Context<Self>) {
        for request in requests {
            match request {
                WindowRequest::Run(cmd) => self.run_command(cmd, window, cx),
                WindowRequest::Dialog(ask) => ask.show(self, window, cx),
                WindowRequest::CloseDialog => self.with_part(dialog::at, window, cx, |d, wcx| d.close(wcx)),
                WindowRequest::Notify => cx.notify(),
                WindowRequest::Menu(menu) => self.menu_request(menu, window, cx),
                // The command goes to its owner as from anywhere else, with the row as `WinRead::pane_row`.
                WindowRequest::RunOnRow(cmd, row) => {
                    let before = self.with_part(nav_pane::at, window, cx, |p, _| p.set_pane_target(Some(row)));
                    self.run_command(cmd, window, cx);
                    self.with_part(nav_pane::at, window, cx, |p, _| p.set_pane_target(before));
                }
                WindowRequest::Call(call) => call(self, window, cx),
                WindowRequest::FocusList => self.focus_list(window, cx),
                WindowRequest::FocusListUnlessPopup => {
                    if !self.bars.menus().popup_open() {
                        self.focus_list(window, cx);
                    }
                }
                WindowRequest::Message(text, error) => self.show_message(text, error, cx),
                WindowRequest::Cycle(what, forward) => {
                    if let Some(cmd) = tool_cycle::next(what, forward, &CommandStates::of(self, window, cx), cx) {
                        self.run_command(cmd, window, cx);
                    }
                }
                WindowRequest::FocusMenuBar => window.focus(&self.focus, cx),
                WindowRequest::CycleFocus(forward) => self.cycle_focus(forward, window, cx),
                WindowRequest::HoverTarget(target) => {
                    self.with_part(frame::at, window, cx, |f, wcx| f.set_hover_target(target, wcx.cx))
                }
                WindowRequest::ForgetHoverTarget => {
                    self.with_part(frame::at, window, cx, |f, _| f.forget_hover_target())
                }
                WindowRequest::ClearHoverTarget => {
                    self.with_part(frame::at, window, cx, |f, wcx| f.clear_hover_target(wcx.cx))
                }
                WindowRequest::RemoveWindow => window.remove_window(),
                WindowRequest::BarActions(actions) => {
                    for action in actions {
                        self.bar_action(action, window, cx);
                    }
                }
            }
        }
    }
}

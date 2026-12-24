//! How the window calls into its parts. A part is a plain struct the window owns; every call into one (a command,
//! a key, an event, a worker's result) goes through [`Root::with_part`], which hands the part a [`WinCx`] (the
//! window, the context, read access to the rest of the window and a queue of [`WindowRequest`]s) and runs the queued
//! requests after the part returns, in order. A part never reaches into a sibling: what it needs of the window
//! besides itself it reads through [`WinRead`] or asks for with a request.

use super::Root;
use super::bar_mode::BarMode;
use super::command_state::CommandStates;
use super::dialog;
use super::dialog::Ask;
use super::frame;
pub(super) use super::menu_request::MenuRequest;
use super::nav_pane;
use super::nav_pane::NavPane;
use super::tool_cycle;
use super::toolbar::Cycle;
use super::workspace::Workspace;
use crate::app_state::settings_store::SettingsStore;
use crate::commands::Cmd;
use crate::list::{FileList, ListPane};
use crate::sidebar::Row;
use crate::tabs::Tabs;
use crate::tabs::menu::BarAction;
use crate::window_list::TabBundle;
use filemar_core::navigation::Visibility;
use filemar_core::session::WindowGeometry;
use filemar_core::session::WindowId;
use filemar_core::step::Step;
use filemar_core::toolbar::ToolbarGroup;
use filemar_ui_base::notice::Notice;
use filemar_view::item_targets::Targets;
use gpui::{App, Context, Entity, Window};
use std::path::PathBuf;

/// What every read of the window holds that no part lends out: copied from the window before a part is lent, so
/// every accessor gives all of it.
#[derive(Clone, Copy)]
pub(super) struct WinFacts {
    bar_mode: BarMode,
    popup_open: bool,
    /// A command bar button's drop-down is open.
    bar_menu_open: bool,
    layout: WinLayout,
}

/// How the window is laid out, as its session keeps it.
#[derive(Clone, Copy)]
pub(super) struct WinLayout {
    pub(super) geometry: WindowGeometry,
    /// The navigation pane's width.
    pub(super) sidebar_width: f32,
}

/// What a part may read of the window besides itself: the tabs (the active tab and its list), the window's session
/// id, the navigation pane's row an item command acts on while it runs from the pane, and the [`WinFacts`]. A part
/// that holds one of the borrowed fields itself reads its own instead (the window link its id, the navigation pane
/// its row); the workspace holds the tabs, so its read is a `WinRead<OwnTabs>`, which has no tab accessors.
pub(super) struct WinRead<'a, T = Tabs> {
    tabs: &'a T,
    id: &'a WindowId,
    pane: Option<&'a Row>,
    facts: WinFacts,
}

/// The tabs of a read lent to the workspace: it reads its own.
pub(super) struct OwnTabs;

impl<T> Clone for WinRead<'_, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for WinRead<'_, T> {}

/// A part's accessor for [`Root::with_part`] that lends `root.<field path>` beside the window's complete read:
/// `part_at!(/// doc \n at: Part = bars.status);`.
macro_rules! part_at {
    ($(#[$doc:meta])* $name:ident: $part:ty = $($field:ident).+) => {
        $(#[$doc])*
        pub(super) fn $name(root: &mut $crate::app::Root) -> (&mut $part, $crate::app::part::WinRead<'_>) {
            let facts = root.facts();
            let read = $crate::app::part::WinRead::of(&root.workspace, &root.id, root.panes.pane(), facts);
            (&mut root.$($field).+, read)
        }
    };
}
pub(super) use part_at;

impl<'a, T> WinRead<'a, T> {
    /// A read with the borrowed fields given one by one (for the parts that hold one of them).
    pub(super) fn new(tabs: &'a T, id: &'a WindowId, pane: Option<&'a Row>, facts: WinFacts) -> Self {
        Self { tabs, id, pane, facts }
    }

    pub(super) fn layout(&self) -> WinLayout {
        self.facts.layout
    }

    /// Whether a popup menu is open.
    pub(super) fn popup_open(&self) -> bool {
        self.facts.popup_open
    }

    /// Whether a command bar button's drop-down is open.
    pub(super) fn bar_menu_open(&self) -> bool {
        self.facts.bar_menu_open
    }

    /// The navigation pane's row an item command acts on while it runs from the pane.
    pub(super) fn pane_row(&self) -> Option<&'a Row> {
        self.pane
    }

    /// The window's session id.
    pub(super) fn id(&self) -> &'a WindowId {
        self.id
    }

    /// Which bars and side panes the window shows.
    pub(super) fn bar_mode(&self) -> BarMode {
        self.facts.bar_mode
    }
}

impl<'a> WinRead<'a, OwnTabs> {
    /// The read with the workspace's own `tabs`.
    pub(super) fn over(self, tabs: &'a Tabs) -> WinRead<'a> {
        WinRead::new(tabs, self.id, self.pane, self.facts)
    }
}

impl<'a> WinRead<'a> {
    /// What a part reads from the window's other parts (the fields its accessor does not lend out).
    pub(super) fn of(workspace: &'a Workspace, id: &'a WindowId, pane: &'a NavPane, facts: WinFacts) -> Self {
        Self::new(&workspace.tabs, id, pane.pane_target(), facts)
    }

    /// The window's tabs as saved (session, tab sessions), with their shells.
    pub(super) fn live_bundle(&self, cx: &App) -> TabBundle {
        super::workspace::live_bundle(self.tabs, cx)
    }

    /// The folders that open in new tabs or windows: the row's folder, or the list's target folders.
    pub(super) fn target_folders(&self, cx: &App) -> Vec<filemar_fs::path::Place> {
        super::items::target_folders(self.pane, self.active_pane(), cx)
    }

    /// The pane of the list an item command acts on: none while it runs from the navigation pane, else the active
    /// list's.
    pub(super) fn target_pane(&self) -> Option<Entity<ListPane>> {
        if self.pane.is_some() { None } else { self.active_pane() }
    }

    /// The other half's folder in a split view (when it can take items).
    pub(super) fn other_half_folder(&self) -> Option<PathBuf> {
        let tabs = self.tabs;
        let other = tabs.other_half()?;
        tabs.strip().tabs()[other].drop_folder().map(filemar_fs::path::Place::to_path)
    }

    /// The items an item command acts on: the pane's row while the command runs from the pane, else the active
    /// list's targets (its selection, or what its view picked; `None` without a list).
    pub(super) fn targets(&self, cx: &App) -> Option<Targets> {
        super::items::targets(self.pane, self.active_pane(), cx)
    }

    /// What a transfer command takes: the pane's row while the command runs from the pane, else the active list's
    /// targets (`None` without a list).
    pub(super) fn transfer_sources(&self, cx: &App) -> Option<super::external::TransferSources> {
        super::items::transfer_sources(self.pane, self.active_pane(), cx)
    }

    /// Whether the command bar is shown (not for a shell tab or the jobs view, nor without bars).
    pub(super) fn command_bar_shown(&self, cx: &App) -> bool {
        let tab = self.tabs.strip().active_tab();
        self.facts.bar_mode.tool_bars() && tab.kind().shows_list() && SettingsStore::read(cx).layout.show_command_bar
    }

    /// Whether the command bar is shown and shows `group`.
    pub(super) fn toolbar_group_shown(&self, group: ToolbarGroup, cx: &App) -> bool {
        self.command_bar_shown(cx) && SettingsStore::read(cx).layout.toolbar.visibility(group) == Visibility::Shown
    }

    /// The window's tabs.
    pub(super) fn tabs(&self) -> &'a Tabs {
        self.tabs
    }

    /// Every list's pane in the window.
    pub(super) fn all_panes(&self) -> Vec<Entity<ListPane>> {
        self.tabs.strip().tabs().iter().filter_map(|t| t.content().pane().cloned()).collect()
    }

    /// Every list of the window (each half of a split view is a tab).
    pub(super) fn all_lists(&self) -> Vec<Entity<FileList>> {
        self.tabs.strip().tabs().iter().filter_map(|t| t.content().list().cloned()).collect()
    }

    /// The lists shown: the active tab's and the other half's of a split view.
    pub(super) fn shown_lists(&self) -> impl Iterator<Item = Entity<FileList>> + 'a {
        self.tabs.shown_lists().cloned()
    }

    /// The active tab's list's pane, the door for calls that may reach the views.
    pub(super) fn active_pane(&self) -> Option<Entity<ListPane>> {
        self.tabs.strip().active_tab().content().pane().cloned()
    }

    /// The active tab's file list (none for the jobs view or a shell tab).
    pub(super) fn active_list(&self) -> Option<Entity<FileList>> {
        self.tabs.strip().active_tab().content().list().cloned()
    }
}

/// A part's accessor for [`Root::with_part`]: lends the part out beside what it may read of the rest of the window.
pub(super) type PartAt<P, T = Tabs> = for<'r> fn(&'r mut Root) -> (&'r mut P, WinRead<'r, T>);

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
    /// Show a message in the status bar for a few seconds.
    Message(Notice),
    /// One step through the choices of the command bar's Sort, Group by or View button.
    Cycle(Cycle, Step),
    /// Give the window's own focus handle the keyboard (the menu bar's keys arrive at the window's key handler).
    FocusMenuBar,
    /// Move the keyboard to the next or previous shown pane.
    CycleFocus(Step),
    /// The window under a tab drag outside the bar, which shows the gap where the tabs would land (with its x and the
    /// number of tabs; `None`: no window there).
    HoverTarget(Option<crate::windows::GapAt>),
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
pub(super) struct WinCx<'a, 'w, T = Tabs> {
    pub(super) read: WinRead<'a, T>,
    pub(super) window: &'a mut Window,
    pub(super) cx: &'a mut Context<'w, Root>,
    requests: Vec<WindowRequest>,
}

impl<T> WinCx<'_, '_, T> {
    pub(super) fn request(&mut self, request: WindowRequest) {
        self.requests.push(request);
    }

    /// Calls `f` on the part `at` gives once the calling part returned, through [`Root::with_part`] (at the same
    /// point among the requests as a request asked here).
    pub(super) fn later<P: ?Sized + 'static, U: 'static>(
        &mut self,
        at: PartAt<P, U>,
        f: impl FnOnce(&mut P, &mut WinCx<'_, '_, U>) + 'static,
    ) {
        self.request(WindowRequest::Call(Box::new(move |root, window, cx| root.with_part(at, window, cx, f))));
    }
}

/// A part that owns commands (the command table's owner column names it); `T`: the tabs its read lends.
pub(super) trait CommandTarget<T = Tabs> {
    /// Runs `cmd`; only called for commands this part owns, once they are enabled.
    fn run(&mut self, cmd: Cmd, wcx: &mut WinCx<'_, '_, T>);
    /// Whether `cmd` can run now; `None`: not decided here (the window's rules apply).
    fn enabled(&self, cmd: Cmd, read: WinRead<'_>, cx: &App) -> Option<bool>;
    /// Whether a toggle or choice is on (a check mark); `None`: none here.
    fn checked(&self, cmd: Cmd, read: WinRead<'_>, cx: &App) -> Option<bool>;
}

impl Root {
    /// What a part may read of the window, for the window's own reads (a part's accessor builds it from the fields
    /// it does not lend out).
    pub(super) fn win_read(&self) -> WinRead<'_> {
        WinRead::of(&self.workspace, &self.id, self.panes.pane(), self.facts())
    }

    /// Which bars and side panes the window shows.
    pub(super) fn bar_mode(&self) -> BarMode {
        let frame = self.bars.frame();
        let shown = self.workspace.tabs.shown_tabs().map(crate::tabs::Tab::kind);
        BarMode::of(frame.tab_only(), frame.shell_tabs_without_bars(), shown)
    }

    /// What every read of the window holds besides the borrowed parts; taken before an accessor lends a part out.
    pub(super) fn facts(&self) -> WinFacts {
        WinFacts {
            bar_mode: self.bar_mode(),
            popup_open: self.bars.menus().popup_open(),
            bar_menu_open: self.bars.menus().tools().is_open(),
            layout: WinLayout {
                geometry: self.bars.frame().geometry(),
                sidebar_width: self.panes.pane().sidebar_width(),
            },
        }
    }

    /// Calls `f` on the part `at` gives (with what the part may read), then runs the requests it made, in order.
    pub(super) fn with_part<P: ?Sized, R, T>(
        &mut self,
        at: PartAt<P, T>,
        window: &mut Window,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut P, &mut WinCx<'_, '_, T>) -> R,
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
                WindowRequest::Message(notice) => self.show_message(notice, cx),
                WindowRequest::Cycle(what, step) => {
                    if let Some(cmd) = tool_cycle::next(what, step, &CommandStates::of(self, window, cx), cx) {
                        self.run_command(cmd, window, cx);
                    }
                }
                WindowRequest::FocusMenuBar => window.focus(&self.focus, cx),
                WindowRequest::CycleFocus(step) => self.cycle_focus(step, window, cx),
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

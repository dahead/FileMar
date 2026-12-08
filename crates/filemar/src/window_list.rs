//! The open windows of the process: a registry global with every window's session id, title, groups and screen
//! bounds (menus of the other windows list them, tab drags find the window under the pointer), and what a window
//! asks of the process around it ([`Process`]: opening windows, the other filemar processes, quitting), which the
//! process level implements and installs before the first window opens. Saving the session is scheduled here and
//! done by the process (it adds the windows waiting in the tray).

use crate::screen::{ScreenPoint, ScreenRect};
use crate::tabs::TabId;
use crate::window_ref::WindowRef;
use filemar_core::folder_colors::Rgb;
use filemar_core::machine::FontFamily;
use filemar_core::session::{GroupId, TabGroup, TabState, TabStrip, WindowId, WindowSession};
use filemar_core::step::Step;
use filemar_fs::ids::Pid;
use gpui::{AnyWindowHandle, App, BorrowAppContext as _, Bounds, Global, Pixels, Point};
use std::time::Duration;

/// [`Step`] in its sent form, a bool that is true for [`Step::Previous`] (up).
mod up_flag {
    use filemar_core::step::Step;
    use serde::{Deserialize, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(step: &Step, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_bool(*step == Step::Previous)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Step, D::Error> {
        Ok(if bool::deserialize(d)? { Step::Previous } else { Step::Next })
    }
}

/// Tabs on their way to another window (or a new one), with their groups.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(from = "BundleWire", into = "BundleWire")]
pub(crate) struct TabBundle {
    pub(crate) tabs: Vec<MovingTab>,
    pub(crate) groups: Vec<TabGroup>,
    /// The active tab's index; clamped where it is used.
    pub(crate) active: usize,
    /// The results of its compare views, held on the way (never sent to another process: they stay there).
    pub(crate) results: Vec<crate::compared::SharedResult>,
}

/// A tab on its way: its saved state and what only this process has of it (`None` after a move to another process,
/// and for a tab read from a file).
#[derive(Clone, Debug)]
pub(crate) struct MovingTab {
    pub(crate) state: TabState,
    pub(crate) here: Option<TabHere>,
}

impl TabBundle {
    /// One tab showing `place`.
    pub(crate) fn single(place: filemar_fs::path::Place) -> TabBundle {
        TabBundle::of(TabStrip::single(TabState::at(place)))
    }

    /// The tabs of `strip`, with nothing only this process has (read from a file, or a saved tab session).
    pub(crate) fn of(strip: TabStrip) -> TabBundle {
        let TabStrip { tabs, groups, active } = strip;
        let tabs = tabs.into_iter().map(|state| MovingTab { state, here: None }).collect();
        TabBundle { tabs, groups, active, results: Vec::new() }
    }

    /// The tabs as saved.
    pub(crate) fn strip(&self) -> TabStrip {
        let tabs = self.tabs.iter().map(|t| t.state.clone()).collect();
        TabStrip { tabs, groups: self.groups.clone(), active: self.active }
    }

    /// The tabs as saved, dropping what only this process has of them.
    pub(crate) fn into_strip(self) -> TabStrip {
        let tabs = self.tabs.into_iter().map(|t| t.state).collect();
        TabStrip { tabs, groups: self.groups, active: self.active }
    }

    /// The parked shells of the tabs.
    pub(crate) fn parked(&self) -> impl Iterator<Item = crate::terminal::TermSessionId> + '_ {
        self.tabs.iter().filter_map(|t| t.here.as_ref()).flat_map(|h| h.parked.iter().copied())
    }
}

/// A bundle as sent to another process: its tabs, groups and active tab, nothing of what only this process has.
#[derive(serde::Serialize, serde::Deserialize)]
struct BundleWire {
    #[serde(with = "filemar_core::session::tab_list")]
    tabs: Vec<TabState>,
    groups: Vec<TabGroup>,
    active: usize,
}

impl From<BundleWire> for TabBundle {
    fn from(wire: BundleWire) -> Self {
        TabBundle::of(TabStrip { tabs: wire.tabs, groups: wire.groups, active: wire.active })
    }
}

impl From<TabBundle> for BundleWire {
    fn from(bundle: TabBundle) -> Self {
        let TabStrip { tabs, groups, active } = bundle.into_strip();
        BundleWire { tabs, groups, active }
    }
}

/// What a moving tab has only in this process: never saved nor sent to another process, where job ids start again
/// and a parked shell does not exist.
#[derive(Clone, Debug, Default)]
pub(crate) struct TabHere {
    /// The tab is a compare view made in this process (its result may still be in memory); one without this is
    /// dropped when it arrives.
    pub(crate) compare_here: bool,
    /// Its running shells, parked by the window it leaves, one id for each of the first terminals of its saved state.
    pub(crate) parked: Vec<crate::terminal::TermSessionId>,
}

/// A window of this process about to open: its saved state without its tabs (place, size, sidebar), and its tabs
/// with what only this process has of them. A window waiting in the tray is kept as one.
#[derive(Debug)]
pub(crate) struct OpenWindow {
    /// Its strip is empty: the tabs are in `tabs`.
    frame: WindowSession,
    tabs: TabBundle,
}

impl OpenWindow {
    /// A window as saved in the session.
    pub(crate) fn saved(mut session: WindowSession) -> OpenWindow {
        let strip = std::mem::take(&mut session.strip);
        OpenWindow { frame: session, tabs: TabBundle::of(strip) }
    }

    /// A window with the place and size of `session` (its own tabs are dropped) showing `tabs`.
    pub(crate) fn new(mut session: WindowSession, tabs: TabBundle) -> OpenWindow {
        session.strip = TabStrip::default();
        OpenWindow { frame: session, tabs }
    }

    /// The window's state without its tabs.
    pub(crate) fn frame(&self) -> &WindowSession {
        &self.frame
    }

    /// The window's state as saved, with its tabs.
    pub(crate) fn session(&self) -> WindowSession {
        WindowSession { strip: self.tabs.strip(), ..self.frame.clone() }
    }

    pub(crate) fn into_tabs(self) -> TabBundle {
        self.tabs
    }
}

/// A group as other windows and processes see it (group menus, the settings page).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct GroupInfo {
    pub(crate) id: GroupId,
    #[serde(with = "crate::tabs::group_name_text")]
    pub(crate) name: Option<crate::tabs::GroupName>,
    pub(crate) color: Rgb,
    pub(crate) tabs: usize,
}

/// A change of a tab group, from its chip's menu, the tab bar or the settings' tab groups page (those it sends to
/// another filemar process for one of its windows, by variant name; the tab bar's own ones are never sent).
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(crate) enum GroupCmd {
    /// Sent as the text, empty for no name.
    Rename(GroupId, #[serde(with = "crate::tabs::group_name_text")] Option<crate::tabs::GroupName>),
    Recolor(GroupId, Rgb),
    /// Move the group before the previous group or after the next one in its window; sent as the bool "up".
    Reorder(GroupId, #[serde(with = "up_flag")] Step),
    MoveToNewWindow(GroupId),
    /// Move the group to the window with this id.
    MoveToWindow(GroupId, WindowRef),
    /// Dissolve the group; its tabs stay open.
    Ungroup(GroupId),
    /// Close the group with its tabs.
    Close(GroupId),
    /// A new group without tabs at the end of the bar.
    NewGroup,
    /// Collapse or expand the group.
    #[serde(skip)]
    Toggle(GroupId),
    /// Ask for the group's new name.
    #[serde(skip)]
    StartRename(GroupId),
    /// Move the group past its right (next) or left (previous) neighbor.
    #[serde(skip)]
    Move(GroupId, Step),
    /// A new tab in the group, showing the active tab's folder.
    #[serde(skip)]
    NewTab(GroupId),
}

/// A window of another process.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct PeerWindow {
    pub(crate) pid: Pid,
    /// The window (its own process sends it as its own).
    pub(crate) id: WindowRef,
    pub(crate) title: String,
    /// The window on screen; `None` where the system does not tell.
    pub(crate) rect: Option<ScreenRect>,
    /// Number of tabs.
    #[serde(default)]
    pub(crate) tabs: usize,
    /// Tab groups in tab bar order (the settings' tab groups page).
    #[serde(default)]
    pub(crate) groups: Vec<GroupInfo>,
}

impl PeerWindow {
    pub(crate) fn contains(&self, p: ScreenPoint) -> bool {
        self.rect.is_some_and(|r| r.contains(p))
    }
}

/// Another window in a "Move … to window" menu.
#[derive(Clone, Debug)]
pub(crate) struct OtherWindow {
    /// "Window 2" ([`window_label`]).
    pub(crate) label: String,
    pub(crate) window: WindowRef,
    pub(crate) title: String,
}

impl OtherWindow {
    /// The windows of `all` (each with its title) other than `except`, labeled by their place in `all`: this
    /// process' windows in the order they were opened, then the other processes' ones.
    pub(crate) fn list(all: impl IntoIterator<Item = (WindowRef, String)>, except: &WindowRef) -> Vec<OtherWindow> {
        (all.into_iter().enumerate())
            .filter(|(_, (window, _))| window != except)
            .map(|(n, (window, title))| OtherWindow { label: window_label(n), window, title })
            .collect()
    }
}

/// "Window n" for the window at place `n` (from 0) of all filemar windows.
pub(crate) fn window_label(n: usize) -> String {
    filemar_i18n::tf!("common.window", n + 1)
}

/// An open window as the other windows see it.
#[derive(Clone, Debug)]
pub(crate) struct WindowInfo {
    pub(crate) id: WindowId,
    pub(crate) title: String,
    /// Number of tabs.
    pub(crate) tabs: usize,
    pub(crate) groups: Vec<GroupInfo>,
    /// The window (its root view is the window layer's).
    pub(crate) handle: AnyWindowHandle,
    /// Screen bounds (logical pixels); the origin is unknown (zero) on Wayland ([`Windows::positions_known`]).
    pub(crate) bounds: Bounds<Pixels>,
}

impl WindowInfo {
    fn same_content(&self, other: &WindowInfo) -> bool {
        self.title == other.title && self.tabs == other.tabs && self.groups == other.groups
    }
}

/// The window under a screen point, with the point's x in the window.
#[derive(Clone, Copy, Debug)]
pub(crate) struct WindowUnder {
    pub(crate) window: AnyWindowHandle,
    pub(crate) x: f32,
}

#[derive(Default)]
pub(crate) struct Windows {
    /// Open windows in the order they were opened ("Window 2").
    pub(crate) list: Vec<WindowInfo>,
    /// Session ids, most recently focused last (the session keeps this order; the last one gets new folders).
    pub(crate) focus_order: Vec<WindowId>,
    /// UI font family of new windows.
    pub(crate) font: Option<FontFamily>,
    /// A session save is scheduled.
    save_pending: bool,
    /// Window positions are known: not on Wayland, which tells no client where its windows are. A window at the
    /// screen's origin (0, 0) is a real position elsewhere.
    pub(crate) positions_known: bool,
}

impl Global for Windows {}

impl Windows {
    pub(crate) fn get(cx: &App) -> &Windows {
        cx.global::<Windows>()
    }

    /// The windows other than `own` for "Move … to window" menus, this process' ones and then the windows of
    /// other filemar processes.
    pub(crate) fn others_with_peers(own: &WindowId, cx: &App) -> Vec<OtherWindow> {
        let mine = Self::get(cx).list.iter().map(|w| (WindowRef::own(w.id), w.title.clone()));
        let peers = process(cx).peer_windows(cx).into_iter().map(|w| (w.id, w.title));
        OtherWindow::list(mine.chain(peers).collect::<Vec<_>>(), &WindowRef::own(*own))
    }

    /// The window focused last, or the one opened last.
    pub(crate) fn last_used(&self) -> Option<AnyWindowHandle> {
        let focused = self.focus_order.last().and_then(|id| self.handle_of(id));
        focused.or(self.list.last().map(|w| w.handle))
    }

    pub(crate) fn handle_of(&self, id: &WindowId) -> Option<AnyWindowHandle> {
        self.list.iter().find(|w| &w.id == id).map(|w| w.handle)
    }

    /// The window (other than `except`) under screen point `p`, with `p`'s x in its coordinates. Most recently
    /// focused first: it is most likely on top. Nothing on Wayland, where window positions are unknown.
    pub(crate) fn window_at(&self, p: Point<Pixels>, except: Option<&WindowId>) -> Option<WindowUnder> {
        self.focus_order.iter().rev().filter(|&id| Some(id) != except).find_map(|id| {
            let w = self.list.iter().find(|w| &w.id == id)?;
            (self.positions_known && w.bounds.contains(&p))
                .then(|| WindowUnder { window: w.handle, x: f32::from(p.x - w.bounds.origin.x) })
        })
    }
}

/// What a window asks of the process around it: opening windows, the windows of the other filemar processes (tabs
/// and groups go there, a tab drag hovers over them), the tray, quitting and restarting. The process level
/// implements it and installs it before the first window opens ([`set_process`]).
pub(crate) trait Process {
    /// The windows of this process changed (one opened or closed, its tabs or groups changed): the other processes
    /// learn it.
    fn windows_changed(&self, cx: &mut App);
    /// A window got the focus: coming from another process' window, its windows may have changed.
    fn focus_changed(&self, cx: &mut App);
    /// The windows of other filemar processes ("Move to window" menus, the settings' tab groups page).
    fn peer_windows(&self, cx: &App) -> Vec<PeerWindow>;
    /// Writes the session with every window, the ones waiting in the tray included.
    fn save_session(&self, cx: &mut App);
    /// Opens a window with `bundle`'s tabs, sized like window `near` and placed below-right of it, or at screen
    /// position `at`.
    fn open_bundle(&self, bundle: TabBundle, near: Option<&WindowId>, at: Option<Point<Pixels>>, cx: &mut App);
    /// Gives `bundle` to window `target` (dropped at its x `x`, or added at the end) and brings it to the front.
    fn give_tabs(&self, target: AnyWindowHandle, bundle: TabBundle, x: Option<f32>, cx: &mut App);
    /// Opens the most recently closed window again.
    fn reopen_closed(&self, cx: &mut App);
    /// The other processes' window under screen point `p`: its process.
    fn peer_at(&self, p: ScreenPoint, cx: &App) -> Option<Pid>;
    /// A tab drag of this process hovers at screen point `screen` outside its windows: the window of another process
    /// under it shows the gap for `count` tabs (the previous one hides it).
    fn hover_peer(&self, screen: Option<ScreenPoint>, count: usize, cx: &mut App);
    /// Tabs dropped at screen point `p`: given to the other process' window there. Returns them when there is none.
    fn drop_on_peer(&self, p: Option<ScreenPoint>, bundle: TabBundle, cx: &mut App) -> Option<TabBundle>;
    /// Tabs for window `window` of another process, dropped at its x `x`. Returns them when no process has it.
    fn give_to_peer(&self, window: &WindowRef, bundle: TabBundle, x: Option<f32>, cx: &mut App) -> Option<TabBundle>;
    /// The process of window `window`, when another process has it.
    fn peer_of(&self, window: &WindowRef, cx: &App) -> Option<Pid>;
    /// A change of a group of window `window` of another process.
    fn group_cmd_to_peer(&self, window: &WindowRef, cmd: GroupCmd, cx: &App);
    /// Tabs `ids` of window `window` in process `pid` were dropped on this process' window `to` at its x `x`.
    fn take_from_peer(&self, pid: Pid, window: WindowId, ids: Vec<TabId>, to: WindowId, x: f32, cx: &App);
    /// Closed windows wait in the tray instead of ending the process.
    fn runs_in_background(&self, cx: &App) -> bool;
    /// Window `id` goes into the tray, to open again as `window`.
    fn hide_window(&self, window: OpenWindow, id: &WindowId, cx: &mut App);
    /// Quits as soon as no file operation runs any more.
    fn exit_when_done(&self, cx: &mut App);
    /// Cancels every file operation and quits once they have stopped.
    fn cancel_and_quit(&self, cx: &mut App);
    /// Quits the process.
    fn quit(&self, cx: &mut App);
    /// Restarts with administrator rights (the whole session comes along).
    fn restart_elevated(&self, cx: &mut App);
    /// Restarts into the downloaded update (the whole session comes along).
    fn install_update(&self, cx: &mut App);
}

struct ProcessLink(&'static dyn Process);

impl Global for ProcessLink {}

/// Installs the process around the windows (once, before the first window).
pub(crate) fn set_process(process: &'static dyn Process, cx: &mut App) {
    cx.set_global(ProcessLink(process));
}

/// The process around the windows.
pub(crate) fn process(cx: &App) -> &'static dyn Process {
    cx.global::<ProcessLink>().0
}

/// Creates the registry (once, before the first window).
pub(crate) fn init(font: Option<FontFamily>, cx: &mut App) {
    let positions_known = filemar_platform::WindowSystem::named(cx.compositor_name()).tells_positions();
    cx.set_global(Windows { font, positions_known, ..Default::default() });
}

/// Adds or refreshes window `info` (its tabs, groups or title changed). Returns whether anything changed. The
/// other processes learn of a new window and of changed tabs or groups (their settings list every window's groups).
pub(crate) fn publish(info: WindowInfo, cx: &mut App) -> bool {
    let mut announce = false;
    let changed = cx.update_global::<Windows, _>(|w, _| match w.list.iter_mut().find(|x| x.id == info.id) {
        Some(old) if old.same_content(&info) && old.bounds == info.bounds => false,
        Some(old) => {
            announce = old.tabs != info.tabs || old.groups != info.groups;
            *old = info;
            true
        }
        None => {
            w.focus_order.push(info.id);
            w.list.push(info);
            announce = true;
            true
        }
    });
    if announce {
        process(cx).windows_changed(cx);
    }
    changed
}

/// Window `id` got the focus: it moves to the end of the focus order.
pub(crate) fn activated(id: &WindowId, cx: &mut App) {
    cx.update_global::<Windows, _>(|w, _| {
        if w.focus_order.last() != Some(id) {
            w.focus_order.retain(|x| x != id);
            w.focus_order.push(*id);
        }
    });
    process(cx).focus_changed(cx);
}

/// Window `id` closed.
pub(crate) fn forget(id: &WindowId, cx: &mut App) {
    cx.update_global::<Windows, _>(|w, _| {
        w.list.retain(|x| &x.id != id);
        w.focus_order.retain(|x| x != id);
    });
    process(cx).windows_changed(cx);
}

/// Changes within this time are saved together.
const SAVE_DELAY: Duration = Duration::from_millis(1500);

/// Saves the session soon (once for all changes until then): a burst of changes (dragging a window, clicking
/// through tabs) is written once, by the saver thread, off the UI thread.
pub(crate) fn schedule_save(cx: &mut App) {
    let pending = cx.update_global::<Windows, _>(|w, _| std::mem::replace(&mut w.save_pending, true));
    if pending {
        return;
    }
    cx.spawn(async move |cx| {
        cx.background_executor().timer(SAVE_DELAY).await;
        cx.update(|cx| {
            cx.update_global::<Windows, _>(|w, _| w.save_pending = false);
            process(cx).save_session(cx);
        });
    })
    .detach();
}

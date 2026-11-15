//! What a functional self-test step works with ([`Env`]): the measured window (its `Root` through GPUI window
//! updates), the process' globals (`Shared`, the open windows, the file operations) and the log. Keys are
//! dispatched to this window only (`Window::dispatch_keystroke`, no system-wide input).

use crate::app::Root;
use crate::commands::Cmd;
use crate::shared::Shared;
use crate::tabs::Tabs;
use crate::tabs::menu::TabCmd;
use crate::windows::{WindowInfo, Windows};
use gpui::{App, AppContext as _, BorrowAppContext as _, Context, Keystroke, Window, WindowHandle};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Clone, Copy, Default)]
pub struct Tally {
    pub ok: usize,
    pub failed: usize,
}

pub struct Env<'a> {
    pub cx: &'a mut App,
    /// The measured window.
    pub win: WindowHandle<Root>,
    /// Time since the step started (first run).
    pub waited: Duration,
    /// How long the frame before this step took (ms).
    pub frame_ms: f64,
    pub(super) log: &'a Path,
    pub(super) out: &'a mut String,
    pub(super) tally: &'a mut Tally,
}

impl Env<'_> {
    /// Logs `what` as passed or failed, with `detail` (shown for both, so a log tells what was seen).
    pub fn check(&mut self, what: &str, ok: bool, detail: impl AsRef<str>) {
        let detail = detail.as_ref();
        let mark = if ok { "OK    " } else { "FAILED" };
        let _ = write!(self.out, "{mark} {what}");
        if !detail.is_empty() {
            let _ = write!(self.out, "   {}", detail.replace('\n', " | "));
        }
        self.out.push('\n');
        if ok {
            self.tally.ok += 1;
        } else {
            self.tally.failed += 1;
        }
    }

    /// A line in the log that is neither passed nor failed.
    pub fn note(&mut self, text: impl AsRef<str>) {
        let _ = writeln!(self.out, "--     {}", text.as_ref());
    }

    /// filemar is about to exit on its own: writes the log so far and arms the check that it really exits
    /// (`label`, logged once GPUI's run loop has ended, or as failed after a time limit).
    pub fn expect_exit(&mut self, label: &str) {
        let Tally { ok, failed } = *self.tally;
        let _ = writeln!(self.out, "-- before the exit: {ok} passed, {failed} failed");
        super::log::append_log(self.log, &std::mem::take(self.out));
        super::log::expect_exit(self.log, label.to_owned());
    }

    /// Waits while `busy` holds, up to `limit`; afterwards the step goes on (and should check the result).
    pub fn wait_while(&self, busy: bool, limit: Duration) -> bool {
        busy && self.waited < limit
    }

    /// Runs `f` on the measured window's `Root` (`None` once the window is closed).
    pub fn root<R>(&mut self, f: impl FnOnce(&mut Root, &mut Window, &mut Context<Root>) -> R) -> Option<R> {
        self.win.update(self.cx, f).ok()
    }

    /// Reads the measured window's `Root`.
    pub fn read<R: Default>(&self, f: impl FnOnce(&Root, &App) -> R) -> R {
        self.win.read(self.cx).map(|root| f(root, self.cx)).unwrap_or_default()
    }

    pub fn shared(&self) -> &Shared {
        Shared::get(self.cx)
    }

    /// Changes the shared state (nothing is written in this mode).
    pub fn shared_mut<R>(&mut self, f: impl FnOnce(&mut Shared) -> R) -> R {
        self.cx.update_global::<Shared, _>(|s, _| f(s))
    }

    /// The measured window's session id.
    pub fn own_id(&self) -> String {
        self.read(|r, _| r.id.clone())
    }

    /// Every open window (registry of `crate::windows`).
    pub fn windows(&self) -> Vec<WindowInfo> {
        Windows::get(self.cx).list.clone()
    }

    pub fn tabs<R: Default>(&self, f: impl FnOnce(&Tabs) -> R) -> R {
        self.read(|r, _| f(&r.tabs))
    }

    /// Changes the tabs directly; the active tab gets its list afterwards.
    pub fn tabs_mut<R: Default>(&mut self, f: impl FnOnce(&mut Tabs) -> R) -> R {
        self.root(|r, window, cx| {
            let out = f(&mut r.tabs);
            r.bench_sync(window, cx);
            out
        })
        .unwrap_or_default()
    }

    /// The id of this window's tab at `index` (0 when there is none).
    pub fn tab_id(&self, index: usize) -> u64 {
        self.tabs(|t| t.tabs.get(index).map_or(0, |tab| tab.id))
    }

    /// A tab command in this window, like the tab bar's.
    pub fn tab_cmd(&mut self, cmd: TabCmd) {
        self.root(|r, window, cx| r.tab_cmd(cmd, window, cx));
    }

    /// A tab command in window `id` (another window).
    pub fn tab_cmd_in(&mut self, id: &str, cmd: TabCmd) {
        if let Some(handle) = Windows::get(self.cx).handle_of(id) {
            let _ = handle.update(self.cx, |r, window, cx| r.tab_cmd(cmd, window, cx));
        }
    }

    /// Closes window `id` like its close button.
    pub fn close_window(&mut self, id: &str) {
        if let Some(handle) = Windows::get(self.cx).handle_of(id) {
            let _ = handle.update(self.cx, |r, window, cx| r.close_window(window, cx));
        }
    }

    /// Opens `folder` in a new tab at the end.
    pub fn open_tab(&mut self, folder: PathBuf) {
        self.root(|r, window, cx| r.bench_open_tab(folder, window, cx));
    }

    /// The active tab's folder.
    pub fn active_path(&self) -> PathBuf {
        self.tabs(|t| t.active_tab().path.clone())
    }

    /// The active list's shown names in display order, its cursor item and its selected names.
    pub fn list_names(&self) -> (Vec<String>, Option<String>, Vec<String>) {
        self.read(|r, cx| r.active_list().map(|l| l.read(cx).bench_names()).unwrap_or_default())
    }

    /// The status bar message (the window's or the active list's) and the active list's load error.
    pub fn list_messages(&self) -> (Option<String>, Option<String>) {
        self.read(|r, cx| {
            let error = r.active_list().and_then(|l| l.read(cx).bench_messages().1);
            (r.bench_message(cx), error)
        })
    }

    /// Selects exactly the items named `names` in the active list.
    pub fn select(&mut self, names: &[&str]) {
        self.root(|r, _, cx| {
            if let Some(list) = r.active_list() {
                list.update(cx, |l, cx| {
                    l.bench_select(names);
                    cx.notify();
                });
            }
        });
    }

    /// Sorts every list of the measured window by name, ascending, and makes it the order of new tabs (the copied
    /// configuration may sort otherwise).
    pub fn sort_by_name(&mut self) {
        let name = filemar_core::listing::sort::SortOrder::default();
        self.shared_mut(|s| {
            s.settings.sort = name;
            s.save_settings();
        });
        self.root(|r, _, cx| {
            for list in r.tabs.tabs.iter().filter_map(|t| t.list.clone()) {
                list.update(cx, |l, cx| l.set_sort(name, cx));
            }
        });
    }

    /// Runs a command like a menu or shortcut would.
    pub fn run(&mut self, cmd: Cmd) {
        self.root(|r, window, cx| r.bench_run(cmd, window, cx));
    }

    /// The active list has read its folder.
    pub fn list_loaded(&self) -> bool {
        matches!(self.read(|r, cx| r.bench_list_state(cx)), Some((_, false)))
    }

    /// Types `text` into the window, one key per character (like a keyboard).
    pub fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            let key = if c == ' ' { "space".to_owned() } else { c.to_string() };
            self.key(&key);
        }
    }

    /// Presses `keystroke` ("shift-f10", "escape") in this window: it goes to the focused element like a real key.
    pub fn key(&mut self, keystroke: &str) {
        let Ok(keystroke) = Keystroke::parse(keystroke) else { return };
        // Without leasing the root view: the key handlers update it themselves.
        let _ = self.cx.update_window(self.win.into(), |_, window, cx| window.dispatch_keystroke(keystroke, cx));
    }

    /// Sends `event` (a mouse button, a change of the modifier keys) to this window.
    pub fn input(&mut self, event: gpui::PlatformInput) {
        let _ = self.cx.update_window(self.win.into(), |_, window, cx| window.dispatch_event(event, cx));
    }

    /// The size of the window's content (px).
    pub fn viewport(&mut self) -> (f32, f32) {
        let size = self.cx.update_window(self.win.into(), |_, window, _| window.viewport_size()).unwrap_or_default();
        (f32::from(size.width), f32::from(size.height))
    }

    /// Presses and releases `keystroke`: GPUI clicks a focused button when Enter or Space is released.
    pub fn press(&mut self, keystroke: &str) {
        self.key(keystroke);
        let Ok(keystroke) = Keystroke::parse(keystroke) else { return };
        let up = gpui::PlatformInput::KeyUp(gpui::KeyUpEvent { keystroke });
        let _ = self.cx.update_window(self.win.into(), |_, window, cx| window.dispatch_event(up, cx));
    }

    /// The key contexts on the path to the focused element ("Dialog", "Button", "TextInput" …).
    pub fn focus_contexts(&mut self) -> String {
        let contexts = self.cx.update_window(self.win.into(), |_, window, _| {
            window.context_stack().iter().map(|c| format!("{c:?}")).collect::<Vec<_>>().join(" > ")
        });
        contexts.unwrap_or_default()
    }

    /// Notes that no screenshots are taken (once per test).
    pub fn note_no_capture(&mut self) {
        self.note("screenshots: GPUI has no frame copy (scripts/headless.sh shot takes them from outside)");
    }
}

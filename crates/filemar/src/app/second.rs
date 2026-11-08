//! The second list (dual pane, Ctrl+Shift+D): a file list right of the tab's list with its own folder, history and
//! navigation bar, one per window (saved with the session). The list that was used last has the focus: commands
//! and keys act on it, and an accent line marks it. Tab switches between the lists; F5 / F6 copy / move the
//! selection to the other list's folder.

use super::Root;
use crate::list::{FileList, ListEvent};
use crate::nav::{NavAction, NavBar};
use crate::shared::Shared;
use crate::theme::{Palette, metrics as m};
use filemar_core::history::History;
use filemar_core::session::DualPane;
use gpui::{
    AnyElement, AppContext as _, BorrowAppContext as _, Context, CursorStyle, Entity, InteractiveElement as _,
    IntoElement, MouseButton, ParentElement as _, Pixels, Point, Styled as _, Subscription, Window, div,
    prelude::FluentBuilder as _, px,
};
use std::path::PathBuf;

const MIN_WIDTH: f32 = m::DUAL_MIN_WIDTH;

pub(super) struct SecondPane {
    pub list: Entity<FileList>,
    pub history: History,
    pub nav: NavBar,
    /// Width in points (0: half of the content row).
    pub width: f32,
    /// The splitter is dragged: pointer x and width when it started.
    resize: Option<(f32, f32)>,
    _subs: [Subscription; 2],
}

impl Root {
    /// The lists on screen: the active tab's and the second list.
    pub fn shown_lists(&self) -> impl Iterator<Item = &Entity<FileList>> {
        self.tabs.active_list().into_iter().chain(self.second.as_ref().map(|s| &s.list))
    }

    /// The list commands act on: the second list while it has the focus, else the active tab's.
    pub fn active_list(&self) -> Option<Entity<FileList>> {
        match &self.second {
            Some(s) if self.second_focused => Some(s.list.clone()),
            _ => self.tabs.active_list().cloned(),
        }
    }

    /// The second list has the focus (and the commands).
    pub(super) fn second_has_focus(&self) -> bool {
        self.second.is_some() && self.second_focused
    }

    pub(super) fn set_second_focused(&mut self, on: bool, cx: &mut Context<Self>) {
        let on = on && self.second.is_some();
        if self.second_focused != on {
            self.second_focused = on;
            cx.notify();
        }
    }

    /// The other list's folder (target of F5 / F6 and of Copy / Move to the second list).
    pub(super) fn second_list_folder(&self, cx: &gpui::App) -> Option<PathBuf> {
        let second = self.second.as_ref()?;
        Some(if self.second_focused {
            self.tabs.active_tab().path.clone()
        } else {
            second.list.read(cx).folder().to_path_buf()
        })
    }

    /// Ctrl+Shift+D: shows the second list (in the folder it had, else the tab's) or hides it.
    pub(super) fn toggle_second_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(second) = self.second.take() {
            self.chrome.dual_pane.path = second.list.read(cx).folder().to_string_lossy().into_owned();
            self.chrome.dual_pane.width = second.width;
            self.second_focused = false;
        } else {
            let folder = match &self.chrome.dual_pane.path {
                p if !p.is_empty() => PathBuf::from(p),
                _ => self.tabs.active_tab().path.clone(),
            };
            self.open_second(folder, window, cx);
            self.second_focused = true;
        }
        self.chrome.dual_pane.visible = self.second.is_some();
        self.focus_list(window, cx);
        crate::windows::session::schedule_save(cx);
        cx.notify();
    }

    pub(super) fn open_second(&mut self, folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let platform = Shared::get(cx).platform;
        let list = cx.new(|cx| {
            let settings = Shared::get(cx).settings.clone();
            let mut list = FileList::new(platform, &settings, cx);
            list.show_folder(folder, cx);
            list
        });
        let sub = cx.subscribe_in(&list, window, |root, list, event: &ListEvent, window, cx| {
            root.second_list_event(list.clone(), event, window, cx)
        });
        let observe = cx.observe(&list, |_, _, cx| cx.notify());
        let width = self.chrome.dual_pane.width.max(0.0);
        self.second = Some(SecondPane {
            list,
            history: History::default(),
            nav: NavBar::default(),
            width,
            resize: None,
            _subs: [sub, observe],
        });
    }

    fn second_list_event(
        &mut self,
        list: Entity<FileList>,
        event: &ListEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(second) = self.second.as_mut() else { return };
        match event {
            ListEvent::Navigated { from, to } => {
                let case = Shared::get(cx).platform.path_case();
                second.history.navigated(&from.to_string_lossy(), &to.to_string_lossy(), case);
                cx.update_global::<Shared, _>(|shared, _| shared.visited(to));
                crate::windows::session::schedule_save(cx);
            }
            ListEvent::Shown(_) => {}
            ListEvent::ContextMenu(at) => {
                self.second_focused = true;
                self.show_list_context_menu(*at, window, cx);
            }
            _ => self.list_glue_event(list, event, window, cx),
        }
        cx.notify();
    }

    /// The second list's state for the session.
    pub(super) fn dual_pane_session(&self, cx: &gpui::App) -> DualPane {
        let mut pane = self.chrome.dual_pane.clone();
        if let Some(s) = &self.second {
            pane.path = s.list.read(cx).folder().to_string_lossy().into_owned();
            pane.width = s.width;
        }
        pane.visible = self.second.is_some();
        pane
    }

    /// Tab / Shift+Tab: the keyboard goes to the other list.
    pub(super) fn switch_lists(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.second_focused = !self.second_focused && self.second.is_some();
        self.focus_list(window, cx);
        cx.notify();
    }

    /// Back, forward, up, refresh and go in the second list (its navigation bar, or a command while it has the
    /// focus).
    pub(super) fn second_nav(&mut self, action: NavAction, cx: &mut Context<Self>) {
        let Some(second) = self.second.as_mut() else { return };
        let list = second.list.clone();
        let current = list.read(cx).folder().to_string_lossy().into_owned();
        match action {
            NavAction::Back | NavAction::Forward => {
                let back = matches!(action, NavAction::Back);
                let target = if back { second.history.go_back(&current) } else { second.history.go_forward(&current) };
                if let Some(target) = target {
                    list.update(cx, |l, cx| l.show_folder(PathBuf::from(target), cx));
                }
            }
            NavAction::HistoryJump(back, steps) => {
                let mut current = current;
                let mut target = None;
                for _ in 0..steps.max(1) {
                    let next =
                        if back { second.history.go_back(&current) } else { second.history.go_forward(&current) };
                    let Some(next) = next else { break };
                    current = next.clone();
                    target = Some(next);
                }
                if let Some(target) = target {
                    list.update(cx, |l, cx| l.show_folder(PathBuf::from(target), cx));
                }
            }
            NavAction::Up => list.update(cx, |l, cx| l.go_up(cx)),
            NavAction::Refresh => list.update(cx, |l, cx| l.refresh(cx)),
            NavAction::Go(path) | NavAction::GoNewTab(path) => list.update(cx, |l, cx| l.navigate(path, cx)),
        }
        crate::windows::session::schedule_save(cx);
    }

    /// Width of the second list in a content row of `row` points.
    pub(super) fn second_width(&self, row: f32) -> Option<f32> {
        let second = self.second.as_ref()?;
        let width = if second.width > 0.0 { second.width } else { row / 2.0 };
        Some(width.clamp(MIN_WIDTH, (row - MIN_WIDTH).max(MIN_WIDTH)))
    }

    /// The second list with its splitter, right of the tab's list in a content row of `row` points.
    pub(super) fn second_pane(&mut self, row: f32, p: &'static Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let width = self.second_width(row)?;
        let focused = self.second_focused;
        let second = self.second.as_ref()?;
        let resizing = second.resize.is_some();
        let splitter = div()
            .id("second_splitter")
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(-3.0))
            .w(px(6.0))
            .cursor(CursorStyle::ResizeLeftRight)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |root, e: &gpui::MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if let Some(s) = root.second.as_mut() {
                        s.resize = Some((f32::from(e.position.x), width));
                    }
                }),
            );
        let pane = div()
            .id("second_pane")
            .relative()
            .flex_none()
            .w(px(width))
            .h_full()
            .bg(p.content)
            .border_l_1()
            .border_color(p.divider)
            .capture_any_mouse_down(cx.listener(|root, _, _, cx| root.set_second_focused(true, cx)))
            .child(second.list.clone())
            .when(focused, |d| d.child(accent_line(p)))
            .child(splitter)
            .when(resizing, |d| {
                d.child(crate::widgets::drag::tracker(cx, Self::second_resize_move, Self::second_resize_end))
            });
        Some(pane.into_any_element())
    }

    fn second_resize_move(&mut self, pos: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(second) = self.second.as_mut() else { return };
        let Some((x0, w0)) = second.resize else { return };
        let max = (f32::from(window.viewport_size().width) - MIN_WIDTH).max(MIN_WIDTH);
        second.width = (w0 + x0 - f32::from(pos.x)).clamp(MIN_WIDTH, max);
        cx.notify();
    }

    fn second_resize_end(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(second) = self.second.as_mut() {
            second.resize = None;
        }
        crate::windows::session::schedule_save(cx);
        cx.notify();
    }

    /// The accent line over the tab's list while two lists are shown and it has the focus.
    pub(super) fn main_list_marker(&self, p: &Palette) -> Option<AnyElement> {
        (self.second.is_some() && !self.second_focused).then(|| accent_line(p).into_any_element())
    }
}

/// The 2-point accent line at the top of the list with the focus.
fn accent_line(p: &Palette) -> gpui::Div {
    div().absolute().top_0().left_0().right_0().h(px(m::FOCUS_LINE)).bg(p.accent)
}

impl Root {
    /// The navigation bar state of the tab's list or (`second`) of the second list.
    pub(super) fn nav_of(&mut self, second: bool) -> &mut NavBar {
        match &mut self.second {
            Some(s) if second => &mut s.nav,
            _ => &mut self.chrome.nav,
        }
    }

    pub(super) fn nav_ref(&self, second: bool) -> &NavBar {
        match &self.second {
            Some(s) if second => &s.nav,
            _ => &self.chrome.nav,
        }
    }

    /// The folder shown by the tab's list or (`second`) the second list.
    pub(super) fn side_folder(&self, second: bool, cx: &gpui::App) -> PathBuf {
        match &self.second {
            Some(s) if second => s.list.read(cx).folder().to_path_buf(),
            _ => self.tabs.active_tab().path.clone(),
        }
    }

    /// What one list's navigation bar asks for: that list gets the focus and acts.
    pub(super) fn side_nav(&mut self, second: bool, action: NavAction, window: &mut Window, cx: &mut Context<Self>) {
        self.second_focused = second && self.second.is_some();
        self.nav_action(action, window, cx);
    }

    /// Where the navigation bar row splits (window x of the second list's left edge) while it is shown.
    pub(super) fn second_split(&self, window: &Window, cx: &gpui::App) -> Option<f32> {
        let settings = &Shared::get(cx).settings;
        let width = f32::from(window.viewport_size().width);
        let preview = match (settings.show_preview, settings.preview_width) {
            (false, _) => 0.0,
            (true, w) if w > 0.0 => w,
            _ => m::PREVIEW_WIDTH,
        };
        let sidebar = if settings.show_sidebar { self.chrome.sidebar_width } else { 0.0 };
        let second = self.second_width(width - sidebar - preview)?;
        Some((width - preview - second).max(0.0))
    }
}

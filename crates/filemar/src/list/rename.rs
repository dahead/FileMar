//! Inline rename (F2): a text field over the name with the name without extension selected. Enter or clicking
//! elsewhere renames, Esc cancels. Invalid names are reported next to the field while typing; the rename itself
//! runs on a worker thread. The part `RenameEditor` holds its state.

use super::FileList;
use super::geom::{Rect, V2, v2};
use super::receive::Async;
use crate::theme::metrics as m;
use crate::widgets::{InputEvent, TextInput};
use filemar_core::settings::{Column, ViewMode};
use filemar_fs::listing::ItemIx;
use filemar_fs::listing::row_of;
use gpui::{AppContext as _, Context, Focusable as _, Window};

impl FileList {
    /// An inline rename is open.
    pub(crate) fn is_renaming(&self) -> bool {
        self.rename.is_open()
    }

    /// Starts renaming the focused (or first selected) item.
    pub(crate) fn begin_rename(&mut self, cx: &mut Context<Self>) {
        if !self.items_editable() {
            return;
        }
        let item = self
            .core
            .sel()
            .cursor()
            .filter(|&c| self.core.sel().is_selected(c))
            .or_else(|| self.core.sel().in_order(self.core.shown().view()).next());
        let Some(item) = item else { return };
        let name = self.core.listing().name(item).to_owned();
        self.rename.begin(item, name);
        self.core.viewport_mut().scroll_mut().to_item = Some(item);
        cx.notify();
    }

    /// Rename again while a name is edited (F2 in the field): the next part of the name is selected, the text typed
    /// so far stays.
    pub(crate) fn next_rename_part(&mut self, cx: &mut Context<Self>) {
        if let Some(input) = self.rename.input() {
            input.update(cx, |input, cx| input.next_name_part(cx));
        }
    }

    /// Creates the text field of a requested rename (called while rendering).
    pub(super) fn ensure_rename_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((item, name)) = self.rename.wants_input() else { return };
        let (name, is_dir) = (name.to_owned(), self.core.listing().item(item).is_dir());
        let input = cx.new(|cx| {
            let mut input = TextInput::new(window, cx);
            input.set_name(name, is_dir, cx);
            input
        });
        let sub = cx.subscribe_in(&input, window, |list, _, event: &InputEvent, window, cx| match event {
            InputEvent::Submit => list.finish_rename(true, window, cx),
            InputEvent::Cancel => list.finish_rename(false, window, cx),
            // Switching to another window keeps the rename open (like Explorer); the field has the keyboard
            // again when the window comes back.
            InputEvent::Blur => {
                if list.rename.focused() && window.is_window_active() {
                    list.finish_rename(true, window, cx);
                }
            }
            InputEvent::Changed => list.check_rename(cx),
            InputEvent::Key(_) | InputEvent::BackTab | InputEvent::Paste => {}
        });
        // Focused once the field is part of the drawn frame.
        let focus = input.read(cx).focus_handle(cx);
        let list = cx.entity().downgrade();
        window.on_next_frame(move |window, cx| {
            window.focus(&focus, cx);
            let _ = list.update(cx, |l, _| l.rename.set_focused());
        });
        self.rename.set_input(input, sub);
    }

    fn check_rename(&mut self, cx: &mut Context<Self>) {
        let rules = filemar_platform::current().name_rules();
        let Some(input) = self.rename.input() else { return };
        let problem = rules.problem(rules.clean(input.read(cx).text())).map(|p| p.message());
        self.rename.set_problem(problem);
        cx.notify();
    }

    /// A press in a drawn view: the list takes the focus and a running rename ends, committed. Returns false for a
    /// press at `at` on the rename field itself, which the view then leaves alone.
    pub(super) fn press_ends_rename(&mut self, at: Option<V2>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        window.focus(self.core.focus(), cx);
        if self.rename.is_open() {
            if at.is_some_and(|p| self.rename_rect().is_some_and(|r| r.contains(p))) {
                return false;
            }
            self.finish_rename(true, window, cx);
        }
        true
    }

    /// Ends the rename: `commit` renames (unless the name is invalid – then Enter keeps editing), else cancels.
    pub(super) fn finish_rename(&mut self, commit: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.rename.is_open() {
            return;
        }
        let input = self.rename.input();
        let text = input.map(|input| input.read(cx).text().to_owned());
        if commit && self.rename.problem().is_some() && input.is_some_and(|i| i.read(cx).is_focused(window)) {
            return; // Enter with an invalid name: keep editing, the reason is shown.
        }
        let Some((item, original)) = self.rename.take() else { return };
        if commit && let Some(text) = text {
            self.commit_rename(item, original, &text);
        }
        window.focus(self.core.focus(), cx);
        cx.notify();
    }

    fn commit_rename(&mut self, item: ItemIx, original: String, text: &str) {
        let rules = filemar_platform::current().name_rules();
        let new = rules.clean(text).to_owned();
        if new == original || rules.problem(&new).is_some() {
            return;
        }
        let folder = self.item_folder(item);
        let from = self.item_path(item);
        let case_only = filemar_platform::current().path_case().eq(&new, &original);
        let (send, on_server) = (self.sender(), self.is_remote());
        let _ = crate::worker::start("rename", move || {
            let result = crate::ops::rename::rename_item(&folder, &from, &original, &new, case_only, on_server);
            send(match result {
                Ok(()) => Async::Renamed { folder, old: original, new },
                Err(e) => Async::Error(e.to_string()),
            });
        });
    }

    /// Where the text field goes (window coordinates): over the name of the renamed item; `None` when it is not
    /// shown (the rename ends then).
    pub(super) fn rename_rect(&self) -> Option<Rect> {
        let item = self.rename.item()?;
        let row = row_of(self.core.shown().view(), item)?;
        match self.core.mode() {
            ViewMode::Landscape | ViewMode::Fsn => {
                return self.read_views(|v, vcx| v.scape.rename_rect(vcx, item, m::LIST_ROW_HEIGHT - 4.0));
            }
            ViewMode::Timeline => {
                return self.read_views(|v, vcx| v.timeline.rename_rect(vcx, item, m::LIST_ROW_HEIGHT - 4.0));
            }
            ViewMode::Fps => return Some(self.read_views(|v, _| v.fps.rename_rect(m::LIST_ROW_HEIGHT))),
            ViewMode::Platformer => return Some(self.read_views(|v, _| v.plat.rename_rect(m::LIST_ROW_HEIGHT))),
            ViewMode::Metro => return self.metro_rename_rect(row),
            ViewMode::Icicle | ViewMode::Treemap | ViewMode::Sunburst => {
                return self.read_views(|v, vcx| v.space.rename_rect(vcx, item));
            }
            ViewMode::Calendar => return self.read_views(|v, vcx| v.calendar.rename_rect(vcx, item)),
            ViewMode::Library => return self.read_views(|v, vcx| v.library.rename_rect(vcx, item)),
            _ => {}
        }
        let item = self.core.viewport().layout().item_rect(row).translate(self.core.viewport().origin());
        let icon = self.icon_size();
        let text_left = m::CELL_PAD + icon + m::ICON_GAP - 4.0;
        let h = m::LIST_ROW_HEIGHT - 4.0;
        let cy = item.center().y;
        Some(match self.core.mode() {
            ViewMode::Details => {
                let (x, w) = self
                    .views
                    .classic
                    .header
                    .cols
                    .iter()
                    .find(|c| c.0 == Column::Name)
                    .map_or((0.0, 200.0), |c| (c.1, c.2));
                let left = item.left() + x + text_left;
                Rect::from_min_max(v2(left, cy - h / 2.0), v2(item.left() + x + w - 4.0, cy + h / 2.0))
            }
            ViewMode::List => {
                Rect::from_min_max(v2(item.left() + text_left, cy - h / 2.0), v2(item.right() - 2.0, cy + h / 2.0))
            }
            ViewMode::Tiles => {
                let left = item.left() + m::CELL_PAD + icon + m::ICON_GAP - 2.0;
                let top = (cy - h * 1.5).max(item.top() + 4.0);
                Rect::from_min_max(v2(left, top), v2(item.right() - 4.0, top + h))
            }
            ViewMode::MediumIcons
            | ViewMode::LargeIcons
            | ViewMode::Landscape
            | ViewMode::Timeline
            | ViewMode::Fsn
            | ViewMode::Metro
            | ViewMode::Fps
            | ViewMode::Platformer
            | ViewMode::Icicle
            | ViewMode::Treemap
            | ViewMode::Sunburst
            | ViewMode::Calendar
            | ViewMode::Library => {
                let top = item.top() + 6.0 + icon + 2.0;
                Rect::from_min_max(v2(item.left() + 2.0, top), v2(item.right() - 2.0, top + h))
            }
        })
    }
}

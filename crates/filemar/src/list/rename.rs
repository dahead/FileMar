//! Inline rename (F2): a text field over the name with the name without extension selected. Enter or clicking
//! elsewhere renames, Esc cancels. Invalid names are reported next to the field while typing; the rename itself
//! runs on a worker thread.

use super::FileList;
use super::geom::{Rect, V2, v2};
use super::receive::Async;
use super::selection::row_of;
use crate::theme::metrics as m;
use crate::widgets::{InputEvent, TextInput};
use filemar_core::settings::{Column, ViewMode};
use filemar_fs::listing::ItemIx;
use filemar_fs::listing::Listing;
use gpui::{AppContext as _, Context, Entity, Focusable as _, Subscription, Window};

pub(super) struct Rename {
    item: ItemIx,
    original: String,
    /// Created on the next render (it needs the window); until then only the request exists.
    pub(crate) input: Option<(Entity<TextInput>, Subscription)>,
    /// Why the current text is not a valid name.
    pub(crate) problem: Option<&'static str>,
    /// The field got the keyboard (a blur before that is not the user leaving it).
    focused: bool,
}

impl FileList {
    /// Starts renaming the focused (or first selected) item.
    /// An inline rename is open.
    pub(crate) fn is_renaming(&self) -> bool {
        self.rename.is_some()
    }

    pub(crate) fn begin_rename(&mut self, cx: &mut Context<Self>) {
        if !self.items_editable() {
            return;
        }
        let item = self
            .core
            .sel
            .cursor
            .filter(|&c| self.core.sel.is_selected(c))
            .or_else(|| self.core.sel.in_order(self.core.view()).next());
        let Some(item) = item else { return };
        let name = self.core.listing.name(item).to_owned();
        self.rename = Some(Rename { item, original: name, input: None, problem: None, focused: false });
        self.core.scroll.to_item = Some(item);
        cx.notify();
    }

    /// Rename again while a name is edited (F2 in the field): the next part of the name is selected, the text typed
    /// so far stays.
    pub(crate) fn next_rename_part(&mut self, cx: &mut Context<Self>) {
        if let Some((input, _)) = self.rename.as_ref().and_then(|r| r.input.as_ref()) {
            input.update(cx, |input, cx| input.next_name_part(cx));
        }
    }

    /// A reload replaced `old` by the shown listing (other item numbers): the rename in progress and a pending press
    /// follow their items by name; a renamed item that is gone ends the rename.
    pub(super) fn follow_items(&mut self, old: &Listing) {
        let listing = &self.core.listing;
        let find = |name: &str| listing.ixs().find(|&i| listing.name(i) == name && !listing[i].is_removed());
        if let Some(r) = &mut self.rename {
            match find(&r.original) {
                Some(item) => r.item = item,
                None => self.rename = None,
            }
        }
        self.core.pointer.items_replaced(|item| find(old.name(item)));
    }

    /// Ends a rename whose item is no longer shown (filtered out, deleted).
    pub(super) fn drop_lost_rename(&mut self) {
        if self.rename.as_ref().is_some_and(|r| row_of(self.core.view(), r.item).is_none()) {
            self.rename = None;
        }
    }

    /// Creates the text field of a requested rename (called while rendering).
    pub(super) fn ensure_rename_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(r) = &self.rename else { return };
        if r.input.is_some() {
            return;
        }
        let (name, is_dir) = (r.original.clone(), self.core.listing.item(r.item).is_dir());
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
                if list.rename.as_ref().is_some_and(|r| r.focused) && window.is_window_active() {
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
            let _ = list.update(cx, |l, _| {
                if let Some(r) = &mut l.rename {
                    r.focused = true;
                }
            });
        });
        if let Some(r) = &mut self.rename {
            r.input = Some((input, sub));
        }
    }

    fn check_rename(&mut self, cx: &mut Context<Self>) {
        let rules = filemar_platform::current().name_rules();
        let Some(r) = &mut self.rename else { return };
        let Some((input, _)) = &r.input else { return };
        let text = input.read(cx).text();
        r.problem = rules.problem(rules.clean(text)).map(|p| p.message());
        cx.notify();
    }

    /// A press in a drawn view: the list takes the focus and a running rename ends, committed. Returns false for a
    /// press at `at` on the rename field itself, which the view then leaves alone.
    pub(super) fn press_ends_rename(&mut self, at: Option<V2>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        window.focus(&self.core.focus, cx);
        if self.rename.is_some() {
            if at.is_some_and(|p| self.rename_rect().is_some_and(|r| r.contains(p))) {
                return false;
            }
            self.finish_rename(true, window, cx);
        }
        true
    }

    /// Ends the rename: `commit` renames (unless the name is invalid – then Enter keeps editing), else cancels.
    pub(super) fn finish_rename(&mut self, commit: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(r) = &self.rename else { return };
        let text = r.input.as_ref().map(|(input, _)| input.read(cx).text().to_owned());
        if commit && r.problem.is_some() && r.input.as_ref().is_some_and(|(i, _)| i.read(cx).is_focused(window)) {
            return; // Enter with an invalid name: keep editing, the reason is shown.
        }
        let Some(r) = self.rename.take() else { return };
        if commit && let Some(text) = text {
            self.commit_rename(r.item, r.original, &text);
        }
        window.focus(&self.core.focus, cx);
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
        let _ = std::thread::Builder::new().name("rename".into()).spawn(move || {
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
        let r = self.rename.as_ref()?;
        let row = row_of(self.core.view(), r.item)?;
        match self.core.mode() {
            ViewMode::Landscape | ViewMode::Fsn => {
                return self.read_views(|v, vcx| v.scape.rename_rect(vcx, r.item, m::LIST_ROW_HEIGHT - 4.0));
            }
            ViewMode::Timeline => {
                return self.read_views(|v, vcx| v.timeline.rename_rect(vcx, r.item, m::LIST_ROW_HEIGHT - 4.0));
            }
            ViewMode::Fps => return Some(self.read_views(|v, _| v.fps.rename_rect(m::LIST_ROW_HEIGHT))),
            ViewMode::Platformer => return Some(self.read_views(|v, _| v.plat.rename_rect(m::LIST_ROW_HEIGHT))),
            ViewMode::Metro => return self.metro_rename_rect(row),
            ViewMode::Icicle | ViewMode::Treemap | ViewMode::Sunburst => {
                return self.read_views(|v, vcx| v.space.rename_rect(vcx, r.item));
            }
            ViewMode::Calendar => return self.read_views(|v, vcx| v.calendar.rename_rect(vcx, r.item)),
            ViewMode::Library => return self.read_views(|v, vcx| v.library.rename_rect(vcx, r.item)),
            _ => {}
        }
        let item = self.core.layout.item_rect(row).translate(self.core.origin);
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

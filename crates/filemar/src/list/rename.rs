//! Inline rename (F2): a text field over the name with the name without extension selected. Enter or clicking
//! elsewhere renames, Esc cancels. Invalid names are reported next to the field while typing; the rename itself
//! runs on a worker thread. The part `RenameEditor` holds its state.

use super::FileList;
use super::receive::Async;
use super::rename_editor::Renamed;
use crate::list::view_states::ViewStates;
use crate::widgets::{InputEvent, NameField};
use filemar_core::settings::{ClassicMode, ColumnId};
use filemar_fs::listing::row_of;
use filemar_fs::path::{FileName, Item, NameShape};
use filemar_ui_base::geom::{Rect, v2};
use filemar_ui_base::theme::metrics as m;
use filemar_view::view_roles::RenameAt;
use gpui::{Context, Focusable as _, Window};
use gpui_popup::Layer;
use std::ffi::{OsStr, OsString};

impl FileList {
    /// An inline rename is open.
    pub(crate) fn is_renaming(&self) -> bool {
        self.rename.is_open()
    }

    /// Starts renaming the focused (or first selected) item, else the one the shown view picked.
    pub(in crate::list) fn begin_rename(&mut self, views: &mut ViewStates, cx: &mut Context<Self>) {
        if !self.has_view_targets(views) {
            return self.begin_listed_rename(cx);
        }
        if !self.renames_pick(views) {
            return;
        }
        let Ok([item]) = <[Item; 1]>::try_from(self.targets(views).items) else { return };
        let Some(name) = item.path.file_name().map(OsStr::to_os_string) else { return };
        self.with_view(views, cx, |v, vcx, _| v.reveal_pick(vcx));
        self.rename.begin(Renamed::Picked(item), name);
        cx.notify();
    }

    /// Whether the item the shown view picked can be renamed in it.
    pub(in crate::list) fn renames_pick(&self, views: &ViewStates) -> bool {
        self.has_view_targets(views) && self.read_view(views, |v, _| v.renames_pick())
    }

    /// Starts renaming the focused (or first selected) item of the list's own.
    pub(super) fn begin_listed_rename(&mut self, cx: &mut Context<Self>) {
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
        let name = self.core.listing().os_name(item).to_os_string();
        self.rename.begin(Renamed::Listed(item), name);
        self.core.viewport_mut().scroll_mut().to_item = Some(item);
        cx.notify();
    }

    /// Rename again while a name is edited (F2 in the field): the next part of the name is selected, the text typed
    /// so far stays.
    pub(crate) fn next_rename_part(&mut self, cx: &mut Context<Self>) {
        if let Some(field) = self.rename.name_field() {
            field.next_part(cx);
        }
    }

    /// Creates the text field of a requested rename (called while rendering).
    pub(super) fn ensure_rename_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((subject, name)) = self.rename.wants_input() else { return };
        let shape = match subject {
            Renamed::Listed(item) => NameShape::of(self.core.listing().item(*item).kind()),
            Renamed::Picked(item) => item.name_shape(),
        };
        let name = name.to_owned();
        let field = NameField::new(name, shape, Layer::WINDOW, window, cx);
        let input = field.input().clone();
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
        self.rename.set_input(field, sub);
    }

    fn check_rename(&mut self, cx: &mut Context<Self>) {
        let rules = filemar_platform::current().name_rules();
        let Some(input) = self.rename.input() else { return };
        let problem = rules.problem(rules.clean(input.read(cx).text())).map(|p| p.message());
        self.rename.set_problem(problem);
        cx.notify();
    }

    /// A press in the list: the list takes the focus and a running rename ends, committed. A press on the rename
    /// field and its frame never gets here: the field keeps it.
    pub(super) fn press_ends_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The list has the keyboard before the rename ends, so an invalid name ends it too instead of staying open.
        window.focus(self.core.focus(), cx);
        self.finish_rename(true, window, cx);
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
        let Some((subject, original)) = self.rename.take() else { return };
        if commit && let Some(text) = text {
            self.commit_rename(subject, original, &text);
        }
        window.focus(self.core.focus(), cx);
        cx.notify();
    }

    fn commit_rename(&mut self, subject: Renamed, name: OsString, text: &str) {
        let original = name.to_string_lossy().into_owned();
        let rules = filemar_platform::current().name_rules();
        let new = rules.clean(text).to_owned();
        if new == original || rules.problem(&new).is_some() {
            return;
        }
        let Some(new) = FileName::new(&new) else { return };
        let (folder, path) = match subject {
            Renamed::Listed(item) => (self.item_folder(item), self.item_path(item)),
            Renamed::Picked(Item { path, .. }) => {
                let Some(folder) = path.parent() else { return };
                (folder.to_path_buf(), path)
            }
        };
        let Some(from) = crate::archive::item_path(&path) else { return };
        let send = self.sender();
        filemar_ui_base::worker::spawn("rename", move || {
            let result = crate::ops::rename::rename_item(&from, &new);
            send(match result {
                Ok(()) => Async::Renamed { folder, old: name, new: new.as_str().into() },
                Err(e) => Async::failed(e),
            });
        });
    }

    /// Where the text field goes (window coordinates): over the name of the renamed item; `None` when it is not
    /// shown (the rename ends then).
    pub(super) fn rename_rect(&self, views: &ViewStates) -> Option<Rect> {
        let renamed = match self.rename.subject()? {
            Renamed::Listed(item) => *item,
            Renamed::Picked(_) => return self.read_view(views, |v, vcx| v.rename_pick_at(vcx)),
        };
        let row = row_of(self.core.shown().view(), renamed)?;
        match self.read_view(views, |v, vcx| v.rename_at(vcx, renamed)) {
            RenameAt::Rows => {}
            RenameAt::At(rect) => return Some(rect),
            RenameAt::Hidden => return None,
        }
        let item = self.core.viewport().layout().item_rect(row).translate(self.core.viewport().origin());
        let icon = self.icon_size();
        let text_left = m::CELL_PAD + icon + m::ICON_GAP - 4.0;
        let h = m::LIST_ROW_HEIGHT - 4.0;
        let cy = item.center().y;
        Some(match self.classic_mode() {
            ClassicMode::Details => {
                let name = views.classic.header.column(ColumnId::NAME);
                let (x, w) = name.map_or((0.0, 200.0), |c| (c.x, c.width));
                let left = item.left() + x + text_left;
                Rect::from_min_max(v2(left, cy - h / 2.0), v2(item.left() + x + w - 4.0, cy + h / 2.0))
            }
            ClassicMode::List => {
                Rect::from_min_max(v2(item.left() + text_left, cy - h / 2.0), v2(item.right() - 2.0, cy + h / 2.0))
            }
            ClassicMode::Tiles => {
                let left = item.left() + m::CELL_PAD + icon + m::ICON_GAP - 2.0;
                let sized = !self.core.listing().item(renamed).is_dir();
                let top = filemar_view::rows::tile_name_y(cy, sized) - h / 2.0;
                Rect::from_min_max(v2(left, top), v2(item.right() - 4.0, top + h))
            }
            ClassicMode::MediumIcons | ClassicMode::LargeIcons => {
                let top = item.top() + 6.0 + icon + 2.0;
                Rect::from_min_max(v2(item.left() + 2.0, top), v2(item.right() - 2.0, top + h))
            }
        })
    }
}

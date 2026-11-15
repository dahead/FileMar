//! Inline rename (F2): a text field over the name with the name without extension selected. Enter or clicking
//! elsewhere renames, Esc cancels. Invalid names are reported next to the field while typing; the rename itself
//! runs on a worker thread.

use super::FileList;
use super::geom::{Rect, v2};
use super::receive::Async;
use super::selection::row_of;
use crate::shared::Shared;
use crate::theme::metrics as m;
use crate::widgets::{InputEvent, TextInput};
use filemar_core::listing::Listing;
use filemar_core::naming::split_name;
use filemar_core::settings::{Column, ViewMode};
use gpui::{AppContext as _, Context, Entity, Focusable as _, Subscription, Window};

pub(super) struct Rename {
    item: u32,
    original: String,
    /// Created on the next render (it needs the window); until then only the request exists.
    pub input: Option<(Entity<TextInput>, Subscription)>,
    /// Why the current text is not a valid name.
    pub problem: Option<&'static str>,
    /// The field got the keyboard (a blur before that is not the user leaving it).
    focused: bool,
    /// The row is no item yet: the id of the type of the plugin's node that is created with the typed name.
    draft: Option<String>,
}

impl FileList {
    /// Starts renaming the focused (or first selected) item.
    /// An inline rename is open.
    pub fn is_renaming(&self) -> bool {
        self.rename.is_some()
    }

    pub fn begin_rename(&mut self, cx: &mut Context<Self>) {
        let item =
            self.sel.cursor.filter(|&c| self.sel.is_selected(c)).or_else(|| self.sel.in_order(&self.view).next());
        let Some(item) = item else { return };
        // A plugin's node is renamed by its plugin where its type allows it.
        let node = self.is_virtual_entry(item as usize);
        if (node && !self.node_can(item as usize, filemar_plugin_api::abi::CAN_RENAME))
            || (!node && !self.may_change_selected(filemar_plugin_api::abi::CAN_RENAME))
        {
            return;
        }
        let name = self.listing.name(item as usize).to_owned();
        self.rename = Some(Rename { item, original: name, input: None, problem: None, focused: false, draft: None });
        self.scroll.to_item = Some(item);
        cx.notify();
    }

    /// Starts the name entry of the new row `item`, which becomes a node of the type `node_type`.
    pub(super) fn begin_draft_rename(&mut self, item: u32, node_type: String) {
        let original = self.listing.name(item as usize).to_owned();
        let draft = Some(node_type);
        self.rename = Some(Rename { item, original, input: None, problem: None, focused: false, draft });
        self.scroll.to_item = Some(item);
    }

    /// The name of the item being renamed, as the listing has it now (self-test).
    pub fn bench_rename_target(&self) -> Option<&str> {
        self.rename.as_ref().map(|r| self.listing.name(r.item as usize))
    }

    /// A reload replaced `old` by the shown listing (other item numbers): the rename in progress and a pending press
    /// follow their items by name; a renamed item that is gone ends the rename.
    pub(super) fn follow_items(&mut self, old: &Listing) {
        let listing = &self.listing;
        let find = |name: &str| {
            (0..listing.len()).find(|&i| listing.name(i) == name && !listing.item(i).is_removed()).map(|i| i as u32)
        };
        if let Some(r) = &mut self.rename {
            match find(&r.original).filter(|_| r.draft.is_none()) {
                Some(item) => r.item = item,
                // The row of a node to create is not part of what was read.
                None => self.rename = None,
            }
        }
        self.pointer.items_replaced(|item| find(old.name(item as usize)));
    }

    /// Ends a rename whose item is no longer shown (filtered out, deleted).
    pub(super) fn drop_lost_rename(&mut self) {
        if self.rename.as_ref().is_some_and(|r| row_of(&self.view, r.item).is_none())
            && let Some(r) = self.rename.take()
            && r.draft.is_some()
        {
            self.remove_draft(r.item);
        }
    }

    /// Creates the text field of a requested rename (called while rendering).
    pub(super) fn ensure_rename_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(r) = &self.rename else { return };
        if r.input.is_some() {
            return;
        }
        let (name, is_dir) = (r.original.clone(), self.listing.item(r.item as usize).is_dir());
        // The whole placeholder name of a new node is replaced by what is typed.
        let stem = if r.draft.is_some() { name.len() } else { split_name(&name, is_dir).0.len() };
        let input = cx.new(|cx| {
            let mut input = TextInput::new(window, cx);
            input.set_text(name, cx);
            input.select(0..stem, cx);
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
            InputEvent::Key(_) => {}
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
        let rules = self.platform.name_rules();
        // What a node may be called is its plugin's to say (it answers the rename with the reason).
        let node = self.rename.as_ref().is_some_and(|r| self.is_virtual_entry(r.item as usize));
        let Some(r) = &mut self.rename else { return };
        let Some((input, _)) = &r.input else { return };
        let text = input.read(cx).text();
        r.problem = if node { None } else { rules.problem(rules.clean(text)).map(|p| p.message()) };
        cx.notify();
    }

    /// Ends the rename: `commit` renames (unless the name is invalid – then Enter keeps editing), else cancels.
    pub(super) fn finish_rename(&mut self, commit: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(r) = &self.rename else { return };
        let text = r.input.as_ref().map(|(input, _)| input.read(cx).text().to_owned());
        if commit && r.problem.is_some() && r.input.as_ref().is_some_and(|(i, _)| i.read(cx).is_focused(window)) {
            return; // Enter with an invalid name: keep editing, the reason is shown.
        }
        let Some(r) = self.rename.take() else { return };
        if self.is_virtual_entry(r.item as usize) {
            match (commit, text) {
                (true, Some(text)) => self.commit_node_name(r.item, r.draft, &text, cx),
                _ if r.draft.is_some() => self.remove_draft(r.item),
                _ => {}
            }
        } else if commit && let Some(text) = text {
            self.commit_rename(r.item, r.original, &text);
        }
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn commit_rename(&mut self, item: u32, original: String, text: &str) {
        let rules = self.platform.name_rules();
        let new = rules.clean(text).to_owned();
        if new == original || rules.problem(&new).is_some() {
            return;
        }
        let folder = self.item_folder(item as usize);
        let from = self.item_path(item as usize);
        let to = folder.join(&new);
        let case_only = self.platform.path_case().eq(&new, &original);
        let send = self.sender();
        let _ = std::thread::Builder::new().name("rename".into()).spawn(move || {
            let result = if !case_only && to.symlink_metadata().is_ok() {
                if filemar_core::rename::is_case_alias(&folder, &original, &new) {
                    // A file system that ignores case, mounted on Linux: the "existing" item is this one.
                    filemar_core::rename::rename_case(&folder, &original, &new)
                        .map_err(|e| filemar_core::tf!("Cannot rename “{}”: {}", original, e))
                } else {
                    Err(filemar_core::tf!("Cannot rename: “{}” already exists in this folder.", new))
                }
            } else {
                std::fs::rename(&from, &to).map_err(|e| filemar_core::tf!("Cannot rename “{}”: {}", original, e))
            };
            send(match result {
                Ok(()) => Async::Renamed { folder, old: original, new },
                Err(e) => Async::Error(e),
            });
        });
    }

    /// Where the text field goes (window coordinates): over the name of the renamed item; `None` when it is not
    /// shown (the rename ends then).
    pub(super) fn rename_rect(&self, cx: &gpui::App) -> Option<Rect> {
        let r = self.rename.as_ref()?;
        let row = row_of(&self.view, r.item)?;
        let item = self.layout.item_rect(row).translate(self.origin);
        let icon = Shared::get(cx).settings.icon_size(self.mode) as f32;
        let text_left = m::CELL_PAD + icon + m::ICON_GAP - 4.0;
        let h = m::LIST_ROW_HEIGHT - 4.0;
        let cy = item.center().y;
        Some(match self.mode {
            ViewMode::Details => {
                let (x, w) = self
                    .header
                    .cols
                    .iter()
                    .find(|c| c.0 == super::columns::Col::Std(Column::Name))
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
            ViewMode::MediumIcons | ViewMode::LargeIcons => {
                let top = item.top() + 6.0 + icon + 2.0;
                Rect::from_min_max(v2(item.left() + 2.0, top), v2(item.right() - 2.0, top + h))
            }
        })
    }
}

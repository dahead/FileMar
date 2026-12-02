//! The window's actions on items and lists as one group: handing items to other programs, comparing the two halves
//! of a split view (and files), searching and filtering the active list, and the active list's commands and item
//! dialogs. The window routes each one's commands to
//! its part.

use super::active_list::ActiveList;
use super::compare::CompareSession;
use super::item_actions::ItemActions;
use super::search_ui::SearchUi;
use gpui::{Context, Window};

pub(super) struct Actions {
    /// Handing items to other programs (`item_actions.rs`).
    items: ItemActions,
    /// Comparing the two lists (`compare.rs`).
    compare: CompareSession,
    /// The search box, the command bar's filter and the quick filter chips (`search_ui.rs`, `find_box.rs`,
    /// `filter_field.rs`, `chips.rs`).
    search: SearchUi,
    /// The commands and item dialogs of the active list (`active_list.rs`).
    list: ActiveList,
}

impl Actions {
    // Reads for rendering and the window's own questions; every change goes through `Root::with_part`.
    pub(super) fn items(&self) -> &ItemActions {
        &self.items
    }

    pub(super) fn compare(&self) -> &CompareSession {
        &self.compare
    }

    pub(super) fn search(&self) -> &SearchUi {
        &self.search
    }

    pub(super) fn list(&self) -> &ActiveList {
        &self.list
    }

    pub(super) fn new(window: &mut Window, cx: &mut Context<super::Root>) -> Self {
        Actions {
            items: Default::default(),
            compare: Default::default(),
            search: SearchUi::new(window, cx),
            list: ActiveList::default(),
        }
    }
}

super::part::part_at!(
    /// The item actions part, for [`Root::with_part`](super::Root::with_part).
    items_at: ItemActions = actions.items
);

super::part::part_at!(
    /// The compare part, for [`Root::with_part`](super::Root::with_part).
    compare_at: CompareSession = actions.compare
);

super::part::part_at!(
    /// The search part, for [`Root::with_part`](super::Root::with_part).
    search_at: SearchUi = actions.search
);

super::part::part_at!(
    /// The part over the active list, for [`Root::with_part`](super::Root::with_part).
    list_at: ActiveList = actions.list
);

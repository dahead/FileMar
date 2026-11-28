//! Reordering the navigation pane by dragging. A row of a list the user keeps in order (favorites, tags, saved
//! searches) dragged onto another row of its section takes that row's place; a section header dragged onto another
//! header moves the whole section there. A line in the accent color shows where it lands: below the target when it
//! moves down, above when it moves up; the dragged name follows the pointer. Move up / Move down in the rows' menus
//! do the same without a mouse (favorites left out of the pane are skipped).

use super::Root;
use crate::shared::Shared;
use crate::sidebar::{Entry, Row, Section};
use crate::theme::Palette;
use crate::widgets::drag::DragLabel;
use crate::widgets::menu::MenuEntry;
use filemar_core::i18n::t;
use filemar_core::navigation::move_entry;
use filemar_core::tr_mark;
use gpui::{
    App, AppContext as _, BorrowAppContext as _, Context, Div, InteractiveElement as _, SharedString, Stateful,
    StatefulInteractiveElement as _, StyleRefinement, Styled as _,
};

/// A row being dragged: its section and its index in the list behind the section (settings order).
#[derive(Clone, Copy)]
pub(super) struct RowDrag {
    section: Section,
    index: usize,
}

/// A section header being dragged: the section and its place in the display order.
#[derive(Clone, Copy)]
pub(super) struct HeaderDrag {
    section: Section,
    position: usize,
}

/// The landing line on the target at `to` for an entry dragged from `from` (none on itself or when `fits` is false).
fn landing(style: StyleRefinement, fits: bool, from: usize, to: usize, p: &Palette) -> StyleRefinement {
    match from.cmp(&to) {
        _ if !fits => style,
        std::cmp::Ordering::Less => style.border_b_2().border_color(p.accent),
        std::cmp::Ordering::Greater => style.border_t_2().border_color(p.accent),
        std::cmp::Ordering::Equal => style,
    }
}

impl Root {
    /// Where `row` stands in the list behind its section, when the user orders that list (its own rows, not the
    /// subfolders of the folder tree).
    pub(super) fn reorder_index(row: &Row, cx: &App) -> Option<usize> {
        if row.sub {
            return None;
        }
        let shared = Shared::get(cx);
        let settings = &shared.settings;
        match row.section {
            Section::Favorites => {
                let (case, path) = (filemar_platform::current().path_case(), row.path.to_string_lossy());
                settings.favorites.iter().position(|f| case.eq(f.path(), &path))
            }
            Section::Tags if row.tag.is_some() => settings.tags.as_deref()?.iter().position(|d| d.name == *row.name),
            Section::SavedSearches if row.saved_search => {
                settings.saved_searches.iter().position(|s| s.name == *row.name)
            }
            _ => None,
        }
    }

    /// Makes `el`, the element of `row`, draggable onto the other rows of its section (lists the user orders).
    pub(super) fn draggable_row(
        &self,
        el: Stateful<Div>,
        row: &Row,
        p: &'static Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let Some(index) = Self::reorder_index(row, cx) else { return el };
        if self.side_renaming(row) {
            return el;
        }
        let (section, name) = (row.section, row.name.clone());
        el.on_drag(RowDrag { section, index }, move |_, _, _, cx| cx.new(|_| DragLabel { name: name.clone(), p }))
            .drag_over::<RowDrag>(move |style, drag, _, _| {
                landing(style, drag.section == section, drag.index, index, p)
            })
            .on_drop(cx.listener(move |root, drag: &RowDrag, _, cx| {
                if drag.section == section {
                    root.move_side_row(section, drag.index, index, cx);
                }
            }))
    }

    /// Makes `el`, the header of `section`, draggable onto the other headers.
    pub(super) fn draggable_header(
        &self,
        el: Stateful<Div>,
        section: Section,
        p: &'static Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let position = Shared::get(cx).settings.sidebar_sections.position(section);
        let name = SharedString::from(t(section.title()));
        el.on_drag(HeaderDrag { section, position }, move |_, _, _, cx| cx.new(|_| DragLabel { name: name.clone(), p }))
            .drag_over::<HeaderDrag>(move |style, drag, _, _| landing(style, true, drag.position, position, p))
            .on_drop(cx.listener(move |_, drag: &HeaderDrag, _, cx| {
                cx.update_global::<Shared, _>(|s, cx| {
                    if s.settings.sidebar_sections.move_to(drag.section, section) {
                        s.save_settings(cx);
                    }
                });
                cx.refresh_windows();
            }))
    }

    /// Moves the entry at `from` of the list behind `section` to `to` (drag and drop, Move up / Move down).
    pub(super) fn move_side_row(&mut self, section: Section, from: usize, to: usize, cx: &mut Context<Self>) {
        let mut moved = false;
        cx.update_global::<Shared, _>(|s, cx| {
            let settings = &mut s.settings;
            moved = match section {
                Section::Favorites => move_entry(&mut settings.favorites, from, to),
                Section::Tags => settings.tags.as_mut().is_some_and(|tags| move_entry(tags, from, to)),
                Section::SavedSearches => move_entry(&mut settings.saved_searches, from, to),
                Section::QuickAccess | Section::Cloud | Section::Drives | Section::Network => false,
            };
            if moved {
                s.save_settings(cx);
            }
        });
        if moved {
            cx.refresh_windows();
        }
    }

    /// Move up / Move down for a row of a list the user orders: past the neighbor the pane shows (empty for other
    /// rows).
    pub(super) fn move_row_entries(&self, row: &Row, cx: &mut Context<Self>) -> Vec<MenuEntry> {
        let Some(index) = Self::reorder_index(row, cx) else { return Vec::new() };
        let shown: Vec<usize> = (self.chrome.sidebar.entries.iter())
            .filter_map(|e| match e {
                Entry::Row(r) if r.section == row.section => Self::reorder_index(r, cx),
                _ => None,
            })
            .collect();
        let at = shown.iter().position(|&i| i == index);
        let before = at.and_then(|a| a.checked_sub(1)).map(|a| shown[a]);
        let after = at.and_then(|a| shown.get(a + 1).copied());
        let section = row.section;
        let weak = cx.weak_entity();
        let entry = |label: &'static str, to: Option<usize>| {
            let weak = weak.clone();
            MenuEntry::item(t(label), move |_, cx| {
                if let Some(to) = to {
                    let _ = weak.update(cx, |root, cx| root.move_side_row(section, index, to, cx));
                }
            })
            .enabled(to.is_some())
        };
        vec![entry(tr_mark!("common.move_up"), before), entry(tr_mark!("common.move_down"), after)]
    }
}

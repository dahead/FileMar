//! Reordering the navigation pane by dragging. A row of a list the user keeps in order (favorites, tags, saved
//! searches) dragged onto another row of its section takes that row's place; a section header dragged onto another
//! header moves the whole section there. A line in the accent color shows where it lands: below the target when it
//! moves down, above when it moves up; the dragged name follows the pointer. Move up / Move down in the rows' menus
//! do the same without a mouse (favorites left out of the pane are skipped).
//!
//! Folders and files dragged out of a list, off the shelf or in from another program become favorites here: dropped
//! on the Favorites header or on the line of the empty section they go to the end of the list, dropped on the gap
//! in front of a favorite (the same line shows it) they go in front of that one. A drop on a favorite folder's row
//! itself still copies or moves into that folder.

use super::Root;
use crate::app_state::settings_store::SettingsStore;
use crate::sidebar::{Entry, Row, Section, Sidebar};
use crate::widgets::drag::DragLabel;
use filemar_core::navigation::{FavoriteSlot, move_entry};
use filemar_i18n::t;
use filemar_i18n::tr_mark;
use filemar_ui_base::theme::{Palette, mix};
use gpui::{
    App, AppContext as _, Context, Div, InteractiveElement, SharedString, Stateful, StatefulInteractiveElement as _,
    StyleRefinement, Styled as _, div, px,
};
use gpui_popup_menu::{MenuEntry, MenuItem};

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

/// Where `row` stands in the list behind its section, when the user orders that list (its own rows, not the
/// subfolders of the folder tree).
pub(super) fn reorder_index(row: &Row, cx: &App) -> Option<usize> {
    if row.is_sub() {
        return None;
    }
    let settings = SettingsStore::read(cx);
    match row.section {
        Section::Favorites => {
            let target = row.favorite()?;
            settings.navigation.favorites.position(&target, filemar_platform::current().path_case())
        }
        Section::Tags => settings.list.tags.as_ref()?.position(row.tag()?),
        Section::SavedSearches if row.saved_search().is_some() => {
            settings.search.saved_searches.iter().position(|s| s.name == *row.name)
        }
        _ => None,
    }
}

/// Makes `el`, the element of `row`, draggable onto the other rows of its section (lists the user orders).
/// (`renaming`: the row is being renamed in place, which keeps the pointer for its field).
pub(super) fn draggable_row(
    el: Stateful<Div>,
    row: &Row,
    renaming: bool,
    p: &'static Palette,
    cx: &mut Context<Root>,
) -> Stateful<Div> {
    let Some(index) = reorder_index(row, cx) else { return el };
    if renaming {
        return el;
    }
    let (section, name) = (row.section, row.name.clone());
    el.on_drag(RowDrag { section, index }, move |_, _, _, cx| cx.new(|_| DragLabel { name: name.clone(), p }))
        .drag_over::<RowDrag>(move |style, drag, _, _| landing(style, drag.section == section, drag.index, index, p))
        .on_drop(cx.listener(move |_, drag: &RowDrag, _, cx| {
            if drag.section == section {
                move_side_row(section, drag.index, index, cx);
            }
        }))
}

/// Makes `el`, the header of `section`, draggable onto the other headers.
pub(super) fn draggable_header(
    el: Stateful<Div>,
    section: Section,
    p: &'static Palette,
    cx: &mut Context<Root>,
) -> Stateful<Div> {
    let position = SettingsStore::read(cx).navigation.sidebar_sections.position(section);
    let name = SharedString::from(t(section.title()));
    el.on_drag(HeaderDrag { section, position }, move |_, _, _, cx| cx.new(|_| DragLabel { name: name.clone(), p }))
        .drag_over::<HeaderDrag>(move |style, drag, _, _| landing(style, true, drag.position, position, p))
        .on_drop(cx.listener(move |_, drag: &HeaderDrag, _, cx| {
            SettingsStore::change_if(cx, |s| s.navigation.sidebar_sections.move_to(drag.section, section));
            cx.refresh_windows();
        }))
}

/// Makes `el` (the Favorites header, the line of the empty section) take dropped folders and files as favorites
/// behind the last one.
pub(super) fn favorites_end<E: InteractiveElement>(el: E, p: &'static Palette) -> E {
    let highlight = mix(p.content, p.accent, 0.28);
    crate::drop::favorites_target(el, FavoriteSlot::End, move |style| style.bg(highlight))
}

/// The gap in front of the favorite `row`, for a row that positions its children: folders and files dropped there
/// become favorites in front of it. The gap reaches a little into both rows it parts, as two zones that draw the
/// landing line at the same height, between the rows (none for other rows).
pub(super) fn favorite_gap(row: &Row, p: &'static Palette, cx: &App) -> Option<[Div; 2]> {
    if row.section != Section::Favorites || row.is_sub() {
        return None;
    }
    let case = filemar_platform::current().path_case();
    let slot = FavoriteSlot::Before(SettingsStore::read(cx).navigation.favorites.id_of(&row.favorite()?, case)?);
    // The rows stand 2 px apart (1 px margin each): the line fills that space.
    let zone = |top: f32| div().absolute().left_0().right_0().top(px(top)).h(px(5.0));
    let above = crate::drop::favorites_target(zone(-5.0), slot, move |s| s.border_b_2().border_color(p.accent));
    let below = crate::drop::favorites_target(zone(-2.0), slot, move |s| s.border_t_2().border_color(p.accent));
    Some([above, below])
}

/// Moves the entry at `from` of the list behind `section` to `to` (drag and drop, Move up / Move down).
fn move_side_row(section: Section, from: usize, to: usize, cx: &mut App) {
    let moved = SettingsStore::change_if(cx, |settings| match section {
        Section::Favorites => settings.navigation.favorites.move_to(from, to),
        Section::Tags => settings.list.tags.as_mut().is_some_and(|tags| tags.move_to(from, to)),
        Section::SavedSearches => move_entry(&mut settings.search.saved_searches, from, to),
        Section::QuickAccess | Section::Cloud | Section::Drives | Section::Network => false,
    });
    if moved {
        cx.refresh_windows();
    }
}

/// Move up / Move down for a row of a list the user orders: past the neighbor the pane shows (empty for other
/// rows).
pub(super) fn move_row_entries(sidebar: &Sidebar, row: &Row, cx: &App) -> Vec<MenuEntry> {
    let Some(index) = reorder_index(row, cx) else { return Vec::new() };
    let shown: Vec<usize> = (sidebar.entries().iter())
        .filter_map(|e| match e {
            Entry::Row(r) if r.section == row.section => reorder_index(r, cx),
            _ => None,
        })
        .collect();
    let at = shown.iter().position(|&i| i == index);
    let before = at.and_then(|a| a.checked_sub(1)).map(|a| shown[a]);
    let after = at.and_then(|a| shown.get(a + 1).copied());
    let section = row.section;
    let entry = |label: &'static str, to: Option<usize>| {
        MenuItem::new(t(label), move |_, cx| {
            if let Some(to) = to {
                move_side_row(section, index, to, cx);
            }
        })
        .enabled(to.is_some())
        .into()
    };
    vec![entry(tr_mark!("common.move_up"), before), entry(tr_mark!("common.move_down"), after)]
}

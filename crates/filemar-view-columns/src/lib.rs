//! The column view of the list (`MODE`, its UI-free [`model`]): Miller columns. Every folder on the way to the tab's
//! folder is a column of its items, from the deepest place of the navigation pane the folder lies below (else the
//! root of the file system or of the server; the way into an archive leads through its file); the item the way leads
//! through lies on gray. The view reads these columns itself ([`sides`]), sorted and with hidden items as the list
//! has them; they are read again when the list's rules change, when the user refreshes the list and when filemar
//! itself changed their folders, not when another program does (they have no watcher). After the tab's folder's
//! column stands the peek column: once the cursor rested for a moment on a folder that is the only item selected, it
//! shows that folder's items in muted text; the tab stays where it is, and a click on one of its rows goes into the
//! folder and selects the row's item. The tab's folder is the active column, and it is the list itself: its rows are
//! the details view's rows with only the name, without a column header, so the selection, the cursor, renaming, the
//! rubber band, dragging and dropping, icons, tags, cut items, the filter and type-ahead work as in the details view
//! ([`active`]). A folder's row ends in a small arrow. The strip of columns glides to its right end after every
//! change of the folder; Shift+wheel or a sideways wheel scrolls it, the wheel over a column scrolls that column. A
//! column has the standard width of the settings until the user gives its folder a width of its own: dragging the
//! line at a column's right edge does, and a double click on that line fits the column to its longest name, or gives
//! a column with a width of its own the standard width back; the settings keep these widths by folder. A click on a
//! row of a parent folder's column takes the tab to that column's folder and selects the row's item (a single click,
//! or only a double click: a setting); a double click on a file opens it, a middle click on a folder opens it in a
//! new tab. A right click on such a row picks its item and opens the item menu for it, and dragging the row drags the
//! item; a picked item takes the place of the list's selection for every item command ([`list_view`]). Items dragged
//! over a side column land in the folder under the pointer, else in the column's folder. Left goes to the parent
//! folder and selects the folder left, Right goes into the folder under the cursor and to its first item ([`keys`]).
//! A place that is no folder (This PC, the trash, a tag, search results) shows the active column alone. Zoom steps
//! through the details view's icon sizes, kept in the view's section of the tab's look. [`paint`] paints a frame,
//! [`list_view`] is the view's interface, [`input`] its mouse, [`settings`] its rows on the settings pages, [`theme`]
//! its sizes and colors.

mod active;
mod input;
mod keys;
mod list_view;
mod model;
mod paint;
mod settings;
mod sides;
mod theme;

use crate::model::{ColumnId, ColumnWidth, ColumnsLook, ColumnsSection, Strip};
use filemar_core::folder_colors::FolderColors;
use filemar_core::settings::{ModeId, ViewId};
use filemar_core::view_sections::Section;
use filemar_fs::path::Place;
use filemar_ui_base::anim::{Anim, Motion};
use filemar_ui_base::geom::Rect;
use filemar_ui_base::pen::Pen;
use filemar_view::registry::{DeepUse, FolderChange, ModeIcon, ModeSpec, ViewSpec, empty_of, make_of};
use filemar_view::view_submenu::SubmenuPart;

/// The view's id, the name of its sections of the settings and of a tab's look.
pub(crate) const ID: ViewId = ViewId::new("columns");

/// The view's mode.
pub(crate) const MODE: ModeId = ModeId::new("Columns");

/// The view's section of a tab's look.
pub(crate) const LOOK: Section<ColumnsLook> = Section::new(ID);

/// The view's section of the settings.
pub(crate) const PREFS: Section<ColumnsSection> = Section::new(ID);

/// A frame split into three upright columns.
fn icon(p: &mut Pen<'_>) {
    p.rect(0.0, 0.0, 13.0, 11.0);
    p.line((-2.2, -5.5), (-2.2, 5.5));
    p.line((2.2, -5.5), (2.2, 5.5));
}

/// Forgets the widths of single folders' columns; returns whether there were some.
fn forget_widths(sections: &mut filemar_core::view_sections::ViewSections) -> bool {
    PREFS.change(sections, |p| p.forget_widths())
}

/// The view's registration.
pub const SPEC: ViewSpec = ViewSpec {
    id: ID,
    modes: &[ModeSpec {
        mode: MODE,
        label: filemar_i18n::tr_mark!("cmd.columns"),
        icon: ModeIcon(icon),
        submenu: None,
        part: SubmenuPart::First,
    }],
    commands: &[],
    make: make_of::<Columns>,
    empty: empty_of::<Columns>,
    folder_look: false,
    stays_on_browse: true,
    folder_change: FolderChange::ShowsTheWay,
    marks_type_ahead: false,
    filter_marks: &[],
    deep: DeepUse::Drops,
    groups: filemar_view::registry::GroupUse::Shows,
    settings: Some(settings::SETTINGS),
    forget_widths: Some(forget_widths),
};

/// A divider being dragged: its column, that column's folder and the width the column has meanwhile (`None` until
/// the pointer moved; it reaches the settings on release, as the folder's own width).
pub(crate) struct Resize {
    column: ColumnId,
    folder: Place,
    width: Option<ColumnWidth>,
}

/// The view's state in one list.
#[derive(Default)]
pub(crate) struct Columns {
    /// The whole view in window coordinates, in the last paint.
    area: Rect,
    /// The tab's folder: the list's own rows.
    active: active::ActiveColumn,
    /// The folders on the way to the tab's folder.
    sides: sides::Sides,
    /// The colors the user gave folders, from the last `settings_changed`.
    colors: FolderColors,
    /// The favorites and tags the side columns mark, and the tags' colors by bit, from the last `settings_changed`.
    marks: model::ItemMarks,
    tag_colors: Vec<gpui::Rgba>,
    /// The view's own preferences (its section of the settings) and the rows a wheel notch scrolls, from the last
    /// `settings_changed`.
    prefs: std::sync::Arc<ColumnsSection>,
    scroll_lines: u32,
    /// How much the view animates, from the last `settings_changed`.
    motion: Motion,
    /// The strip's geometry in the last paint.
    strip: Option<Strip>,
    /// How far the user scrolled the strip sideways (`None`: it rests at its right end, as after every change of
    /// the folder).
    slide: Option<f32>,
    /// The strip's scroll on its way to where it rests (`None` before the first frame of the view).
    glide: Option<Anim>,
    /// The divider the pointer drags.
    resize: Option<Resize>,
    /// The folder whose column the next paint fits to its names (a double click on its divider).
    fit: Option<Place>,
    /// What of a side column is under the pointer: a row or a group head's fold button.
    hover: Option<(ColumnId, model::SideSpot)>,
    /// Where a file drag over a side column would land.
    drop: Option<(ColumnId, sides::DropAt)>,
    /// The side column whose scroll bar the pointer drags.
    thumb: Option<ColumnId>,
    /// What the last click on a side column's row met: a second click right after it (a double click) opens it,
    /// wherever the columns moved to meanwhile.
    clicked: Option<sides::SideItem>,
    /// The left button went down on a side column's row and is still down.
    press: Option<input::SidePress>,
    /// The folder Right went into: once its items are there, the cursor goes to the first of them.
    enter_first: Option<std::path::PathBuf>,
}

//! The column view of the list (`MODE`, its UI-free [`model`]): Miller columns. Every folder on the way to the
//! tab's folder is a column of its items, from the deepest place of the navigation pane the folder lies below (else
//! the root of the file system); the item the way leads through lies on gray. The view reads these columns itself
//! ([`sides`]), sorted and with hidden items as the list has them; they are read again only when the list's rules
//! change, not when another program changes their folders. The tab's folder is the active column, and it is the
//! list itself: its rows are the details view's rows with only the name, without a column header, so the
//! selection, the cursor, renaming, the rubber band, dragging and dropping, icons, tags, cut items, the filter and
//! type-ahead work as in the details view ([`active`]). A folder's row ends in a small arrow. The strip of
//! columns rests at its right end. A place that is no folder on this computer (an archive, a server, This PC, the
//! trash, a tag, search results) shows the active column alone. Zoom steps through the details view's icon sizes,
//! kept in the view's section of the tab's look. [`paint`] paints a frame, [`list_view`] is the view's interface,
//! [`input`] its mouse, [`theme`] its sizes and colors.

mod active;
mod input;
mod list_view;
mod model;
mod paint;
mod sides;
mod theme;

use crate::model::ColumnsLook;
use filemar_core::folder_colors::FolderColors;
use filemar_core::settings::{ModeId, ViewId};
use filemar_core::view_sections::Section;
use filemar_ui_base::geom::Rect;
use filemar_ui_base::pen::Pen;
use filemar_view::registry::{DeepUse, ModeIcon, ModeSpec, ViewSpec, empty_of, make_of};
use filemar_view::view_submenu::SubmenuPart;

/// The view's id, the name of its sections of the settings and of a tab's look.
pub(crate) const ID: ViewId = ViewId::new("columns");

/// The view's mode.
pub(crate) const MODE: ModeId = ModeId::new("Columns");

/// The view's section of a tab's look.
pub(crate) const LOOK: Section<ColumnsLook> = Section::new(ID);

/// A frame split into three upright columns.
fn icon(p: &mut Pen<'_>) {
    p.rect(0.0, 0.0, 13.0, 11.0);
    p.line((-2.2, -5.5), (-2.2, 5.5));
    p.line((2.2, -5.5), (2.2, 5.5));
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
    marks_type_ahead: false,
    filter_marks: &[],
    deep: DeepUse::Drops,
    settings: None,
};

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
}

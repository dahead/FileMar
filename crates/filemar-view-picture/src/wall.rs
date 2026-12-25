//! How the tiles are laid out ([`Wall`]): squares as the media views' grid, or lines of tiles in the pictures' own
//! shapes, built again when the items, the width, the zoom or the sizes read so far change. While the same items stay
//! shown, the first tile in view stays where it is, so neither sizes that arrive nor zooming move the wall away.

use crate::model::{PicturePrefs, TileForm, line_height};
use crate::sizes::{PictureKey, PictureSize, Sizes};
use filemar_fs::listing::Row;
use filemar_ui_base::geom::V2;
use filemar_view::built::ViewStamp;
use filemar_view::layout::{Aspect, GroupStarts, Layout, PictureLines};
use filemar_view::media_tiles::{self, TileShape, TileWidth};
use filemar_view::view_cx::ViewMut;

/// What a layout was made for.
#[derive(Clone, Debug, PartialEq)]
struct Made {
    items: ViewStamp,
    groups: GroupStarts,
    width: f32,
    tile: TileWidth,
    form: TileForm,
    /// The sizes read, where the layout depends on them.
    sizes: Option<u64>,
}

#[derive(Default)]
pub(crate) struct Wall {
    last: Option<(Made, Layout)>,
    /// Pictures whose size is unread stand in the last layout in a common photo's shape.
    waits: bool,
}

impl Wall {
    /// The layout of the shown items in a list `width` wide.
    pub(crate) fn layout(&mut self, vcx: &mut ViewMut<'_>, width: f32, prefs: &PicturePrefs, sizes: &Sizes) -> Layout {
        let (tile, form) = (prefs.tile(), prefs.form);
        let made = Made {
            items: vcx.core.view_stamp(),
            groups: vcx.group_starts(),
            width,
            tile,
            form,
            sizes: (form == TileForm::OwnShape).then(|| sizes.version()),
        };
        if let Some((last, layout)) = &self.last
            && *last == made
        {
            return layout.clone();
        }
        self.waits = false;
        let layout = match form {
            TileForm::Cropped | TileForm::Whole => media_tiles::tile_grid(vcx, width, tile, TileShape::SQUARE),
            TileForm::OwnShape => {
                let aspects = vcx.core.shown().view().iter().map(|&item| {
                    match PictureKey::of(vcx, item).map(|key| sizes.of(key)) {
                        // A folder or another file: a plain tile.
                        None => Aspect::SQUARE,
                        Some(PictureSize::Known(size)) => Aspect::of(size.width, size.height).unwrap_or(Aspect::PHOTO),
                        Some(PictureSize::Unknown) => Aspect::PHOTO,
                        Some(PictureSize::Unread) => {
                            self.waits = true;
                            Aspect::PHOTO
                        }
                    }
                });
                Layout::Lines(PictureLines::new(aspects.collect(), width, line_height(tile), made.groups.clone()))
            }
        };
        if let Some((last, old)) = &self.last
            && last.items == made.items
        {
            keep_place(vcx, old, &layout);
        }
        self.last = Some((made, layout.clone()));
        layout
    }

    /// Whether sizes that are still unread would change the last layout.
    pub(crate) fn waits(&self) -> bool {
        self.waits
    }
}

/// Scrolls so that the tile at the top of the view in layout `old` is there in `new` too, as far above the edge as
/// before for its height.
fn keep_place(vcx: &mut ViewMut<'_>, old: &Layout, new: &Layout) {
    let n = vcx.core.shown().view().len();
    let scroll = vcx.core.viewport_mut().scroll_mut();
    let top = scroll.offset.y;
    if top <= 0.0 {
        return;
    }
    let seen = filemar_ui_base::geom::Rect::from_min_size(V2 { x: 0.0, y: top }, V2 { x: 1.0, y: 1.0 });
    let row: Row = old.visible(seen, n).start();
    let (before, after) = (old.item_rect(row), new.item_rect(row));
    if before.height() > 0.0 {
        scroll.offset.y = (after.top() + (top - before.top()) * after.height() / before.height()).max(0.0);
    }
}

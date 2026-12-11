//! One frame of the video view: the tiles' grid for the list's width and the chosen tile width, then every tile in
//! view (a video's thumbnail cropped to the tile, else a plain tile with icon and name; the hovered tile's name;
//! the selection, focus and drop marks), the rubber band, the empty folder's message and the scroll bar.

use super::VideoWall;
use crate::model::Tile;
use crate::theme as ts;
use filemar_fs::listing::{FileItem, ItemIx};
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::{Painter, Size, faded};
use filemar_ui_base::theme::metrics as m;
use filemar_view::media_tiles::{self, Pointer, TileShape};
use filemar_view::paint::{self, IconCtx, ItemState};
use filemar_view::rows::{Frame, RowsCx};
use filemar_view::view_cx::ViewMut;
use filemar_view::view_host::{Icon, ThumbStamp, with_icons};
use gpui::{App, Bounds, Hitbox, Pixels, Window};

impl VideoWall {
    pub(crate) fn paint_frame(
        &mut self,
        vcx: &mut ViewMut<'_>,
        bounds: Bounds<Pixels>,
        hitbox: Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        let area = Rect::from_bounds(bounds);
        let pointer = Pointer { at: V2::from_point(window.mouse_position()), over: hitbox.is_hovered(window) };
        let layout = media_tiles::tile_grid(area.width(), self.prefs.tile(), TileShape::WIDE);
        let frame = media_tiles::lay_out(vcx, area, layout, pointer);
        let thumbnails = vcx.host().prefs(cx).thumbnails.shown();
        let (scale, list) = (window.scale_factor(), vcx.core.list_id());
        with_icons(vcx.host(), cx, |icons, cx| {
            vcx.core.icon_generation(icons);
            icons.drop_evicted(window, cx);
            let mut pt = Painter::new(window, cx);
            // The tiles ask for their thumbnails themselves; the icons of plain tiles are never thumbnails.
            let mut ic = IconCtx { icons, scale, thumbnails: false, palette: vcx.core.palette() };
            pt.clipped(area, |pt| {
                paint_tiles(vcx, pt, &mut ic, &frame, thumbnails);
                let mut rows = RowsCx::of_view(vcx, &mut self.header);
                rows.paint_band(pt, &frame);
                rows.empty_message(pt, area);
                rows.paint_scroll_bar(pt, pointer.at);
            });
            if ic.icons.take_missed() {
                ic.icons.wait(list);
            }
        });
        if vcx.core.band_autoscroll() {
            filemar_ui_base::anim::request_frame(window, cx);
        }
    }
}

/// Paints the tiles in view.
fn paint_tiles(vcx: &mut ViewMut<'_>, pt: &mut Painter, ic: &mut IconCtx, frame: &Frame, thumbnails: bool) {
    let n = vcx.core.shown().view().len();
    for row in frame.layout.visible(frame.viewport, n) {
        let item = vcx.core.shown().view()[row];
        let rect = frame.screen_rect(frame.layout.item_rect(row));
        if !rect.intersects(frame.clip) {
            continue;
        }
        // Whole points, so two tiles leave no seam between them where their shared edge falls between two pixels.
        let tile = Rect::from_min_max(
            v2(rect.left().floor(), rect.top().floor()),
            v2(rect.right().ceil(), rect.bottom().ceil()),
        );
        let st = ItemState::of(&*vcx.core, item, row);
        let it = *vcx.core.listing().item(item);
        let picture = match Tile::of(&vcx.core.listing().file_type(item)) {
            Tile::Video if thumbnails => thumbnail(vcx, ic, item, &it),
            Tile::Video | Tile::Plain => None,
        };
        pt.clipped(tile, |pt| {
            pt.rect(tile, 0.0, ts::TILE);
            match &picture {
                Some(picture) => paint_picture(vcx, pt, tile, picture, item, &it, st),
                None => paint_plain(vcx, pt, ic, tile, item, &it, st),
            }
            media_tiles::state_marks(pt, tile, st, ic.palette);
        });
    }
}

/// The thumbnail of video `item`, if it is a file on this computer and its thumbnail is made (else it is asked
/// for and the list repaints when it arrives).
fn thumbnail(vcx: &ViewMut<'_>, ic: &mut IconCtx, item: ItemIx, it: &FileItem) -> Option<Icon> {
    if it.is_cloud_only() {
        return None;
    }
    let generation = vcx.core.content().icon_id()?;
    let read = vcx.read();
    let local = read.local_item(item)?;
    ic.icons.thumbnail(local, ThumbStamp::of(it), ts::THUMB_PX, generation)
}

/// A video's tile: its picture scaled to cover the tile, the rest cropped; its name while hovered.
fn paint_picture(
    vcx: &ViewMut<'_>,
    pt: &mut Painter,
    tile: Rect,
    picture: &Icon,
    item: ItemIx,
    it: &FileItem,
    st: ItemState,
) {
    let size = v2(picture.width.max(1) as f32, picture.height.max(1) as f32);
    let scale = (tile.width() / size.x).max(tile.height() / size.y);
    pt.image(Rect::from_center_size(tile.center(), size * scale), &picture.image);
    let fade = vcx.fade(item, it);
    if fade < 1.0 {
        // GPUI images have no opacity of their own: blend towards the tile below.
        pt.rect(tile, 0.0, faded(ts::TILE, 1.0 - fade));
    }
    if st.hovered {
        media_tiles::hover_row(pt, tile, vcx.display_name(item), "");
    }
}

/// A plain tile: the item's icon above its name, both centered.
fn paint_plain(
    vcx: &ViewMut<'_>,
    pt: &mut Painter,
    ic: &mut IconCtx,
    tile: Rect,
    item: ItemIx,
    it: &FileItem,
    st: ItemState,
) {
    pt.stroke(tile, 0.0, 1.0, ts::TILE_EDGE);
    if st.hovered {
        pt.rect(tile, 0.0, ts::HOVER);
    }
    let icon = if tile.height() >= ts::ICON_FROM { ts::ICON } else { ts::ICON_SMALL };
    let line_h = pt.line_height(Size::Body);
    let top = tile.center().y - (icon + ts::NAME_GAP + line_h) / 2.0;
    let icon_rect = Rect::from_min_size(v2(tile.center().x - icon / 2.0, top), v2(icon, icon));
    paint::icon(&vcx.read(), pt, ic, icon_rect, item, icon, ts::TILE);
    let room = (tile.width() - 2.0 * m::CELL_PAD).max(0.0);
    let (line, _) = pt.name_line(vcx.display_name(item), faded(ts::TEXT, vcx.fade(item, it)), room);
    let width = f32::from(line.width());
    pt.line(&line, tile.center().x - width / 2.0, icon_rect.bottom() + ts::NAME_GAP + line_h / 2.0, Size::Body);
}

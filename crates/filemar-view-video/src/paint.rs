//! One frame of the video view: the tiles' grid for the list's width and the chosen tile width, then every tile in
//! view (a video's thumbnail cropped to the tile, else a plain tile with icon and name; over the hovered tile its
//! name, length and picture size, and once the pointer rests there the still of the place the pointer chooses with
//! a line that shows it; in the playing tile the video's frame, faded in over the thumbnail, with a line that
//! shows how far it is; the selection, focus and drop marks), the rubber band, the empty folder's message and the
//! scroll bar. A playing video whose tile is gone or out of view ends here.

use super::VideoWall;
use crate::model::{Tile, VideoKey, facts_text};
use crate::player::Playback;
use crate::preview::{Look, Preview};
use crate::theme as ts;
use filemar_fs::listing::{FileItem, ItemIx, Row, row_of};
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::{Painter, Size, faded};
use filemar_ui_base::theme::metrics as m;
use filemar_view::media_tiles::{self, Marks, Pointer, TileShape};
use filemar_view::paint::{self, IconCtx, ItemState};
use filemar_view::rows::{Frame, RowsCx};
use filemar_view::view_cx::ViewMut;
use filemar_view::view_host::{Icon, ThumbStamp, with_icons};
use gpui::{App, Bounds, Hitbox, Pixels, RenderImage, Window};
use std::sync::Arc;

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
        let now = filemar_ui_base::anim::now();
        // The playing video ends when the list has its item no more or its tile is out of view.
        let playing = self.player.item(vcx.core).filter(|&item| {
            row_of(vcx.core.shown().view(), item)
                .is_some_and(|row| frame.layout.item_rect(row).intersects(frame.viewport))
        });
        if playing.is_none() {
            self.player.stop();
        }
        self.player.advance(window, now);
        let hovered = vcx.core.pointer().hovered.and_then(|row| video_in(vcx, row));
        // The playing tile shows its video, not stills of it.
        let resting = hovered.clone().filter(|key| !self.player.plays(key));
        self.preview.rest_on(vcx, resting, &self.prefs, now);
        self.preview.drop_retired(window);
        let preview = &self.preview;
        let playback = playing.and_then(|item| self.player.playback(item));
        self.scale = window.scale_factor();
        let (scale, list) = (self.scale, vcx.core.list_id());
        with_icons(vcx.host(), cx, |icons, cx| {
            vcx.core.icon_generation(icons);
            icons.drop_evicted(window, cx);
            let mut pt = Painter::new(window, cx);
            // The tiles ask for their thumbnails themselves; the icons of plain tiles are never thumbnails.
            let mut ic = IconCtx { icons, scale, thumbnails: false, palette: vcx.core.palette() };
            pt.clipped(area, |pt| {
                let hovered = Hovered { video: hovered.as_ref(), preview };
                paint_tiles(vcx, pt, &mut ic, &frame, thumbnails, hovered, playback);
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

/// The video shown in `row`: a file on this computer whose content is here.
pub(crate) fn video_in(vcx: &ViewMut<'_>, row: Row) -> Option<VideoKey> {
    let item = row.item(vcx.core.shown().view())?;
    let it = vcx.core.listing().item(item);
    if it.is_cloud_only() || Tile::of(&vcx.core.listing().file_type(item)) != Tile::Video {
        return None;
    }
    Some(VideoKey { path: vcx.local_item(item)?.path(), stamp: ThumbStamp::of(it) })
}

/// What the hovered tile may show of its video.
#[derive(Clone, Copy)]
struct Hovered<'a> {
    /// The video under the pointer, if it is over one.
    video: Option<&'a VideoKey>,
    preview: &'a Preview,
}

impl<'a> Hovered<'a> {
    /// What the hovered `tile` shows of its video, the pointer at `pointer`.
    fn look(self, tile: Rect, pointer: V2) -> (Look<'a>, f32) {
        let fraction =
            if tile.width() > 0.0 { ((pointer.x - tile.left()) / tile.width()).clamp(0.0, 1.0) } else { 0.0 };
        (self.video.map(|key| self.preview.look(key, fraction)).unwrap_or_default(), fraction)
    }
}

/// Paints the tiles in view.
fn paint_tiles(
    vcx: &mut ViewMut<'_>,
    pt: &mut Painter,
    ic: &mut IconCtx,
    frame: &Frame,
    thumbnails: bool,
    hovered: Hovered<'_>,
    playback: Option<Playback<'_>>,
) {
    let n = vcx.core.shown().view().len();
    let pointer = vcx.core.pointer().pos;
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
        let thumbnail = match Tile::of(&vcx.core.listing().file_type(item)) {
            Tile::Video if thumbnails => thumbnail(vcx, ic, item, &it),
            Tile::Video | Tile::Plain => None,
        };
        let playback = playback.filter(|playback| playback.item == item);
        let (look, fraction) = if st.hovered { hovered.look(tile, pointer) } else { (Look::default(), 0.0) };
        // The still under the pointer (the playing tile shows none), else the thumbnail.
        let still = look.still.filter(|_| playback.is_none());
        let below = match (still, &thumbnail) {
            (Some((image, size)), _) => Some(Picture { image, width: size.width(), height: size.height() }),
            (None, Some(icon)) => Some(Picture { image: &icon.image, width: icon.width, height: icon.height }),
            (None, None) => None,
        };
        // The playing video's frame goes over it, and hides it once it has faded in.
        let played = playback.and_then(|playback| playback.shown);
        let below = below.filter(|_| !played.is_some_and(|shown| shown.opaque));
        pt.clipped(tile, |pt| {
            pt.rect(tile, 0.0, ts::TILE);
            if below.is_none() && played.is_none() {
                paint_plain(vcx, pt, ic, tile, item, &it, st);
            } else {
                if let Some(picture) = below {
                    paint_picture(pt, tile, picture, vcx.fade(item, &it));
                }
                if let Some(shown) = played {
                    let (width, height) = (shown.size.width(), shown.size.height());
                    paint_picture(pt, tile, Picture { image: &shown.image, width, height }, 1.0);
                }
                if st.hovered {
                    let facts = look.facts.as_ref().map(facts_text).unwrap_or_default();
                    media_tiles::hover_row(pt, tile, vcx.display_name(item), &facts);
                }
                // How far the playing video is (once its length is known), else the place of the still.
                let progress = match playback {
                    Some(playback) => played
                        .zip(hovered.preview.facts_of(playback.key))
                        .map(|(shown, facts)| shown.at.fraction_of(facts.duration)),
                    None => still.map(|_| fraction),
                };
                if let Some(progress) = progress {
                    media_tiles::progress_line(pt, tile, progress);
                }
            }
            let marks = if playback.is_some() { Marks::FrameOnly } else { Marks::Tinted };
            media_tiles::state_marks(pt, tile, st, ic.palette, marks);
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

/// What fills a video's tile: an image and its size in pixels.
#[derive(Clone, Copy)]
struct Picture<'a> {
    image: &'a Arc<RenderImage>,
    width: u32,
    height: u32,
}

/// A video's tile: its picture scaled to cover the tile, the rest cropped, at opacity `fade`.
fn paint_picture(pt: &mut Painter, tile: Rect, picture: Picture<'_>, fade: f32) {
    let size = v2(picture.width.max(1) as f32, picture.height.max(1) as f32);
    let scale = (tile.width() / size.x).max(tile.height() / size.y);
    pt.image(Rect::from_center_size(tile.center(), size * scale), picture.image);
    if fade < 1.0 {
        // GPUI images have no opacity of their own: blend towards the tile below.
        pt.rect(tile, 0.0, faded(ts::TILE, 1.0 - fade));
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

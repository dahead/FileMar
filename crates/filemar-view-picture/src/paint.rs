//! One frame of the picture view: every tile in view (a picture's thumbnail as the chosen form fills the tile, else a
//! plain tile with icon and name; over the hovered picture its name and size in pixels; a favorite's star and the
//! tags' dots in the upper corners; the selection, focus and drop marks), the groups' heads, the rubber band, the
//! empty folder's message and the scroll bar. Sizes the frame lacks are asked for after it.

use super::PictureWall;
use crate::model::{TileForm, is_picture, size_text, thumb_px};
use crate::sizes::{PictureKey, PictureSize, Sizes};
use filemar_fs::listing::Rows;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::Painter;
use filemar_view::media_tiles::{self, Marks, Picture, Pointer};
use filemar_view::paint::{IconCtx, ItemState};
use filemar_view::rows::{Frame, RowsCx};
use filemar_view::scroll::IdleBar;
use filemar_view::view_cx::ViewMut;
use filemar_view::view_host::with_icons;
use gpui::{App, Bounds, Hitbox, Pixels, Window};

/// How the pictures of a frame are shown.
#[derive(Clone, Copy)]
struct Look<'a> {
    form: TileForm,
    /// The longer side of their thumbnails in pixels; `None` while the settings show no thumbnails.
    thumbnails: Option<u32>,
    sizes: &'a Sizes,
}

impl PictureWall {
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
        let width = filemar_view::scroll::beside_bars(area, 0.0, vcx.core.palette()).width();
        let layout = self.wall.layout(vcx, width, &self.prefs, &self.sizes);
        let frame = media_tiles::lay_out(vcx, area, layout, pointer);
        let scale = window.scale_factor();
        let thumbnails = vcx.host().prefs(cx).thumbnails.shown().then(|| thumb_px(self.prefs.tile(), scale));
        let look = Look { form: self.prefs.form, thumbnails, sizes: &self.sizes };
        with_icons(vcx.host(), cx, |icons, cx| {
            vcx.core.icon_generation(icons);
            icons.drop_evicted(window, cx);
            let mut pt = Painter::new(window, cx);
            // The tiles ask for their thumbnails themselves; the icons of plain tiles are never thumbnails.
            let mut ic = IconCtx::new(icons, scale, false, vcx.core, &pt);
            pt.clipped(area, |pt| {
                paint_tiles(vcx, pt, &mut ic, &frame, look);
                let mut rows = RowsCx::of_view(vcx, &mut self.header);
                rows.paint_group_heads(pt, &frame, &mut ic);
                rows.paint_band(pt, &frame);
                rows.empty_message(pt, area);
                rows.paint_scroll_bar(pt, pointer.at, IdleBar::Shown);
            });
            filemar_view::paint::icons_painted(vcx.core, &mut pt, &mut ic);
        });
        self.read_sizes(vcx, &frame);
        if vcx.core.band_autoscroll() {
            filemar_ui_base::anim::request_frame(window, cx);
        }
    }

    /// Asks for the sizes the frame lacks: the hovered picture's, and where the layout waits for them those of all
    /// pictures, from the first in view to the end and then those before it.
    fn read_sizes(&mut self, vcx: &ViewMut<'_>, frame: &Frame) {
        if self.sizes.is_reading() {
            return;
        }
        let view = vcx.core.shown().view();
        let hovered = vcx.core.pointer().hovered.and_then(|row| row.item(view));
        let rest = if self.wall.waits() {
            let first = frame.layout.visible(frame.viewport, view.len()).start();
            let all = Rows::all(view.len());
            let (before, from) = (Rows::new(all.start(), first), Rows::new(first, all.end()));
            [from.items(view), before.items(view)]
        } else {
            [&[][..], &[][..]]
        };
        self.sizes.read(vcx, hovered.into_iter().chain(rest.into_iter().flatten().copied()));
    }
}

/// Paints the tiles in view.
fn paint_tiles(vcx: &mut ViewMut<'_>, pt: &mut Painter, ic: &mut IconCtx, frame: &Frame, look: Look<'_>) {
    let n = vcx.core.shown().view().len();
    // Tiles show thumbnails at one size, also where only folders are in view: thumbnails made ahead start there.
    if let Some(px) = look.thumbnails
        && let Some(generation) = vcx.core.content().icon_id()
    {
        ic.icons.shows_thumbnails_at(px, generation);
    }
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
        let thumbnail = look
            .thumbnails
            .filter(|_| is_picture(&vcx.core.listing().file_type(item)))
            .and_then(|px| media_tiles::thumbnail(vcx, ic, item, &it, px));
        pt.clipped(tile, |pt| {
            pt.rect(tile, 0.0, media_tiles::TILE);
            match &thumbnail {
                None => media_tiles::plain_tile(vcx, pt, ic, tile, item, &it, st),
                Some(icon) => {
                    let picture = Picture { image: &icon.image, width: icon.width, height: icon.height };
                    media_tiles::picture(pt, tile, picture, look.form.fit(), vcx.fade(item, &it));
                    if st.hovered {
                        let facts = match PictureKey::of(vcx, item).map(|key| look.sizes.of(key)) {
                            Some(PictureSize::Known(size)) => size_text(size),
                            Some(PictureSize::Unread | PictureSize::Unknown) | None => String::new(),
                        };
                        media_tiles::hover_row(pt, tile, vcx.display_name(item), &facts);
                    }
                    media_tiles::picture_marks(vcx, pt, tile, item);
                }
            }
            media_tiles::state_marks(pt, tile, st, ic.palette, Marks::Tinted);
        });
    }
}

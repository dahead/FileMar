//! The objects' pictures: the thumbnails of the files on this computer (in the shown folder, in search results, the
//! trash and tag views) from the shared icon cache – an image's on the painting's canvas, a video's frame on the
//! television's screen, an album's cover in the speaker's window – shrunk to that area in the level's own pixels. A
//! lookup never blocks: a missing thumbnail is requested from the cache's workers and the list is woken when it
//! comes; until then the area is dark at first, then shows its placeholder. A frame shrinks a limited number of
//! arriving thumbnails (the rest wait for the next ones), so a folder full of photos comes in without a slow frame.

use super::render::ObjDraw;
use super::sprites::{SpriteArea, sprites};
use super::stacks::Exhibits;
use crate::model::Exhibit;
use crate::theme as tp;
use filemar_ui_base::color::{pixel, pixel_channels};
use filemar_view::icon::{Arrival, Entrance};
use filemar_view::view_cx::ViewMut;
use filemar_view::view_host::{Icon, ThumbStamp, with_icons};
use gpui::App;

/// Where the object `exhibit` shows its file's picture (`None`: it shows none, or it is no file's object).
pub(super) fn picture_area(exhibit: Exhibit) -> Option<SpriteArea> {
    match exhibit {
        Exhibit::File(class) => sprites().picture_area(class),
        Exhibit::Problem(_) | Exhibit::Folder(_) => None,
    }
}

/// A thumbnail shrunk to its object's picture area.
pub(crate) struct Painting {
    pub(super) pixels: Vec<u32>,
    /// When it came, which its fading in starts from.
    pub(super) arrived: Arrival,
}

impl Exhibits {
    /// Looks up the thumbnails of the paintings in `draws` that have none yet; returns whether the next frame differs:
    /// some wait to be shrunk, are held back or fade in, as `entrance` says.
    pub(crate) fn thumbnails(
        &mut self,
        vcx: &mut ViewMut<'_>,
        draws: &[ObjDraw],
        entrance: Entrance,
        cx: &mut App,
    ) -> bool {
        let stamp = vcx.core.content().index_stamp();
        if self.thumbs_for != Some(stamp) {
            self.thumbs.clear();
            self.thumbs_for = Some(stamp);
        }
        let pictured = |d: &&ObjDraw| picture_area(d.exhibit).is_some();
        let wanted = draws.iter().filter(pictured).any(|d| !self.thumbs.contains_key(&d.item));
        let list = vcx.core.list_id();
        let (mut more, mut missed) = (false, false);
        with_icons(vcx.host(), cx, |icons, _| {
            let generation = vcx.core.icon_generation(icons);
            // Paintings show thumbnails at one size, also where only folders are in view: thumbnails made ahead start
            // there.
            icons.shows_thumbnails_at(tp::THUMB_PX, generation);
            if !wanted {
                return;
            }
            let mut budget = tp::THUMBS_PER_FRAME;
            for d in draws.iter().filter(pictured) {
                let Some(area) = picture_area(d.exhibit) else { continue };
                if self.thumbs.contains_key(&d.item) {
                    continue;
                }
                if budget == 0 {
                    more = true;
                    break;
                }
                let i = d.item;
                // Where the file lies on this computer: in the shown folder, below a search's root, in the trash or
                // a tag view; a file on a server or inside an archive keeps its placeholder.
                let Some(item) = vcx.local_item(i) else { continue };
                let stamp = ThumbStamp::of(&vcx.core.listing()[i]);
                if let Some(icon) = icons.thumbnail(item, stamp, tp::THUMB_PX, generation).into_icon() {
                    let arrived = entrance.made_from(icon.arrived);
                    self.thumbs.insert(d.item, Painting { pixels: shrink(&icon, area), arrived });
                    budget -= 1;
                }
            }
            missed = icons.take_missed();
            if missed {
                icons.wait(list);
            }
        });
        let drew = draws.iter().any(|d| pictured(&d));
        let coming = vcx.core.icons_painted(entrance, drew, missed || more);
        let fades = |d: &ObjDraw| self.thumbs.get(&d.item).is_some_and(|p| entrance.image(p.arrived) < 1.0);
        more || coming || draws.iter().any(fades)
    }
}

/// `icon` cut to the proportions of the picture's `area` around its middle and shrunk to its pixels (each the mean
/// of the pixels it covers).
fn shrink(icon: &Icon, area: SpriteArea) -> Vec<u32> {
    let (cw, ch) = (area.w, area.h);
    let mut out = vec![0xFF808080; cw * ch];
    let Some(bytes) = icon.image.as_bytes(0) else { return out };
    let (w, h) = (icon.width as usize, icon.height as usize);
    if w == 0 || h == 0 || bytes.len() < w * h * 4 {
        return out;
    }
    let k = (w as f32 / cw as f32).min(h as f32 / ch as f32);
    let (ox, oy) = ((w as f32 - cw as f32 * k) / 2.0, (h as f32 - ch as f32 * k) / 2.0);
    for y in 0..ch {
        for x in 0..cw {
            let (x0, y0) = ((ox + x as f32 * k) as usize, (oy + y as f32 * k) as usize);
            let x1 = ((ox + (x + 1) as f32 * k) as usize).clamp(x0 + 1, w);
            let y1 = ((oy + (y + 1) as f32 * k) as usize).clamp(y0 + 1, h);
            let (mut sum, mut n) = ([0u32; 3], 0u32);
            for sy in y0..y1 {
                for sx in x0..x1 {
                    // BGRA, as GPUI keeps images; see-through parts show the canvas behind them.
                    let p = &bytes[(sy * w + sx) * 4..][..4];
                    let a = u32::from(p[3]);
                    let under = pixel_channels(super::sprites::placeholder(x as i32, y as i32));
                    for (c, (v, u)) in sum.iter_mut().zip([p[2], p[1], p[0]].into_iter().zip(under)) {
                        *c += (u32::from(v) * a + u32::from(u) * (255 - a)) / 255;
                    }
                    n += 1;
                }
            }
            let n = n.max(1);
            // Each sum is at most 255 per pixel counted.
            out[y * cw + x] = pixel(sum.map(|c| (c / n) as u8));
        }
    }
    out
}

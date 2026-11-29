//! The paintings' pictures: the thumbnails of image files from the shared icon cache, shrunk to the painting's
//! canvas in the level's own pixels. A lookup never blocks: a missing thumbnail is requested from the cache's
//! workers and the list is woken when it comes; until then the canvas shows its placeholder. Only a few arriving
//! thumbnails are shrunk per frame (the rest in the next ones), so a folder full of photos streams in without a
//! slow frame.

use super::super::FileList;
use super::Plat;
use super::render::{ObjDraw, Pic};
use super::sprites::CANVAS;
use crate::icons::{Icon, Icons, LocalItem};
use crate::list::view_cx::ViewMut;
use crate::shared::Shared;
use crate::theme::plat as tp;
use gpui::{BorrowAppContext, Context};

/// The image class's art index (`fps::art::class_index`).
const IMAGE: u8 = 2;

impl Plat {
    /// Looks up the thumbnails of the paintings in `draws` that have none yet; returns whether some wait to be
    /// shrunk in a later frame.
    pub(super) fn thumbnails(&mut self, vcx: &mut ViewMut<'_>, draws: &[ObjDraw], cx: &mut Context<FileList>) -> bool {
        let stamp = vcx.core.content().index_stamp();
        if self.exhibits.thumbs_for != Some(stamp) {
            self.exhibits.thumbs.clear();
            self.exhibits.thumbs_for = Some(stamp);
        }
        let wanted = draws.iter().any(|d| d.pic == Pic::File(IMAGE) && !self.exhibits.thumbs.contains_key(&d.item));
        let local = vcx.core.place().local_folder().is_some();
        if !wanted || !Shared::get(cx).settings().show_thumbnails || !local || vcx.in_search() {
            return false;
        }
        Icons::ensure(cx);
        let this = cx.entity().downgrade();
        let mut more = false;
        cx.update_global::<Icons, _>(|icons, _| {
            vcx.core.content_mut().icon_generation(icons);
            let Some(folder) = vcx.core.place().local_folder() else { return };
            let mut budget = tp::THUMBS_PER_FRAME;
            for d in draws.iter().filter(|d| d.pic == Pic::File(IMAGE)) {
                if self.exhibits.thumbs.contains_key(&d.item) {
                    continue;
                }
                if budget == 0 {
                    more = true;
                    break;
                }
                let i = d.item;
                let it = &vcx.core.listing()[i];
                let name = vcx.core.listing().os_name(i);
                let stamp = (it.modified, it.size);
                let item = LocalItem::In(folder, name);
                if let Some(icon) = icons.thumbnail(item, stamp, tp::THUMB_PX, vcx.core.content().icon_id()) {
                    self.exhibits.thumbs.insert(d.item, shrink(&icon));
                    budget -= 1;
                }
            }
            if icons.take_missed() {
                icons.wait(this.entity_id());
            }
        });
        more
    }
}

/// `icon` cut to the canvas's proportions around its middle and shrunk to its pixels (each the mean of the pixels
/// it covers).
fn shrink(icon: &Icon) -> Vec<u32> {
    let (cw, ch) = (CANVAS.2, CANVAS.3);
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
                    let under = super::sprites::placeholder(x as i32, y as i32);
                    for (c, (v, s)) in sum.iter_mut().zip([(p[2], 16), (p[1], 8), (p[0], 0)]) {
                        *c += (u32::from(v) * a + ((under >> s) & 0xFF) * (255 - a)) / 255;
                    }
                    n += 1;
                }
            }
            let n = n.max(1);
            out[y * cw + x] = 0xFF00_0000 | (sum[0] / n) << 16 | (sum[1] / n) << 8 | (sum[2] / n);
        }
    }
    out
}

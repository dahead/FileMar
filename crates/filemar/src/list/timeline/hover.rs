//! Hovering in the timeline: what is under the pointer is highlighted at once; after a short rest a tooltip names
//! it — a file with its folder, exact time and size, a cluster with its period, count and kinds, a gap with its
//! length and its exact ends, an axis label with its count — and a picture shows a larger preview a moment later.
//! Timers wake the view for the tooltip and the preview, so a resting pointer draws nothing in between.

use super::super::FileList;
use super::super::format;
use super::super::geom::{Rect, V2, v2};
use super::super::paint::{self, IconCtx};
use super::super::text::{Align, Painter, Size};
use super::Hit;
use crate::theme::timeline as tm;
use filemar_core::i18n::t;
use filemar_core::scape::class::FileClass;
use filemar_core::timeline::calendar::{self, Style};
use filemar_core::timeline::layout::BlockKind;
use filemar_core::timeline::{KINDS, Kind, plausible};
use gpui::{Context, Rgba, Task};
use std::fmt::Write as _;

#[derive(Default)]
pub(super) struct HoverState {
    /// When the pointer came to rest on the hovered thing, and the timer waking the view for tooltip and preview.
    since: f64,
    wake: Option<Task<()>>,
}

/// One line of a tooltip.
struct Line {
    text: String,
    size: Size,
    secondary: bool,
}

impl FileList {
    /// Follows the pointer at `p` (`over`: over the list); returns whether another frame is needed.
    pub(super) fn timeline_hover(&mut self, over: bool, p: V2, cx: &mut Context<Self>) -> bool {
        let tl = &self.timeline;
        let resting = tl.input.idle() && tl.motion.is_none();
        let hit = if over && resting { self.timeline_hit(p) } else { None };
        if hit == self.timeline.hovered {
            return false;
        }
        let tl = &mut self.timeline;
        tl.hovered = hit;
        tl.hover.since = crate::anim::now();
        tl.hover.wake = hit.map(|_| {
            cx.spawn(async move |this, cx| {
                let tip = std::time::Duration::from_secs_f32(tm::TIP_DELAY);
                cx.background_executor().timer(tip).await;
                let _ = this.update(cx, |_, cx| cx.notify());
                let preview = std::time::Duration::from_secs_f32(tm::PREVIEW_DELAY - tm::TIP_DELAY);
                cx.background_executor().timer(preview).await;
                let _ = this.update(cx, |_, cx| cx.notify());
            })
        });
        false
    }

    /// The tooltip's lines for `hit`, and the item whose picture it previews.
    fn timeline_tip(&self, hit: Hit) -> (Vec<Line>, Option<u32>) {
        let tl = &self.timeline;
        let format = filemar_core::datetime::current();
        let now = filemar_core::datetime::now();
        let ws = tl.groups.week_start.unwrap_or_else(calendar::week_start);
        let mut lines = Vec::new();
        let mut push = |text: String, size: Size, secondary: bool| lines.push(Line { text, size, secondary });
        let exact = |time: i64| {
            let mut s = String::new();
            format.write_date(time, &mut s);
            if let Some(at) = calendar::local(time) {
                let _ = write!(s, "  {}", at.format("%H:%M:%S"));
            }
            s
        };
        let mut preview = None;
        match hit {
            Hit::Item(pos) => {
                let item = tl.by_time[pos];
                let i = item as usize;
                let it = *self.listing.item(i);
                push(self.display_name(i).to_owned(), Size::Body, false);
                if let Some(folder) = self.item_path(i).parent() {
                    push(folder.to_string_lossy().into_owned(), Size::Small, true);
                }
                let time = tl.groups.times[pos];
                let when = if plausible(time, now) { exact(time) } else { t("timeline.undated").to_owned() };
                push(format!("{}: {when}", t(tl.date.label())), Size::Small, true);
                if !it.is_dir() {
                    let mut size = String::new();
                    format::size_human(it.size, &mut size);
                    push(size, Size::Small, true);
                    let ext = self.listing.ext(i);
                    let picture = matches!(FileClass::of(ext), FileClass::Image | FileClass::Video);
                    if picture || ext.eq_ignore_ascii_case("pdf") {
                        preview = Some(item);
                    }
                }
            }
            Hit::Cluster(b) => {
                let b = tl.layout.blocks[b];
                if let BlockKind::Cluster { level, group } = b.kind {
                    let mut s = String::new();
                    calendar::label(
                        tl.groups.level(level)[group as usize].start,
                        level,
                        Style::Period,
                        &format,
                        ws,
                        &mut s,
                    );
                    push(s, Size::Body, false);
                }
                push(filemar_core::tn!("common.items", b.count as usize, b.count), Size::Small, true);
                let counts = tl.groups.kind_counts(b.positions());
                for (k, &n) in counts.iter().enumerate().take(KINDS) {
                    if n > 0 {
                        push(format!("{}: {n}", t(Kind::ALL[k].label())), Size::Small, true);
                    }
                }
                push(t("timeline.cluster_hint").to_owned(), Size::Small, true);
            }
            Hit::More(b) => {
                let hidden = tl.layout.blocks[b].hidden();
                push(filemar_core::tf!("timeline.more_hint", hidden), Size::Small, false);
            }
            Hit::Gap(b) => {
                let b = tl.layout.blocks[b];
                let mut s = String::new();
                calendar::duration(b.t0, b.t1, &mut s);
                push(filemar_core::tf!("timeline.gap_tip", s), Size::Body, false);
                push(filemar_core::tf!("timeline.gap_range", exact(b.t0), exact(b.t1)), Size::Small, true);
            }
            Hit::Label(from, to) => {
                let n = tl.groups.between(from, to).len();
                push(filemar_core::tn!("common.items", n, n), Size::Small, false);
                if n > 0 {
                    push(t("timeline.label_hint").to_owned(), Size::Small, true);
                }
            }
        }
        (lines, preview)
    }

    /// The tooltip and the preview of what the pointer rests on.
    pub(super) fn timeline_paint_hover(&self, pt: &mut Painter, ic: &mut IconCtx, _buf: &mut String) {
        let tl = &self.timeline;
        let Some(hit) = tl.hovered else { return };
        let rest = (crate::anim::now() - tl.hover.since) as f32;
        if rest < tm::TIP_DELAY || !tl.input.idle() || tl.motion.is_some() {
            return;
        }
        let p = ic.palette;
        let (lines, preview) = self.timeline_tip(hit);
        let preview = preview.filter(|_| ic.thumbnails && rest >= tm::PREVIEW_DELAY);
        let pad = tm::TIP_PAD;
        let mut w: f32 = 0.0;
        let mut h = 0.0;
        for l in &lines {
            w = w.max(f32::from(pt.shape(&l.text, l.size, p.text).width()));
            h += pt.line_height(l.size);
        }
        let picture = if preview.is_some() { tm::PREVIEW } else { 0.0 };
        w = w.max(picture).min(tm::TIP_WIDTH);
        h += if preview.is_some() { picture + pad } else { 0.0 };
        let size = v2(w + 2.0 * pad, h + 2.0 * pad);
        let area = tl.frame.area;
        let ptr = self.pointer.pos;
        let mut at = ptr + v2(tm::TIP_OFFSET, tm::TIP_OFFSET);
        if at.x + size.x > area.right() {
            at.x = (ptr.x - tm::TIP_OFFSET - size.x).max(area.left());
        }
        if at.y + size.y > area.bottom() {
            at.y = (ptr.y - tm::TIP_OFFSET - size.y).max(area.top());
        }
        let r = Rect::from_min_size(at, size);
        pt.rect(r.translate(v2(0.0, 2.0)), tm::CARD_RADIUS, super::super::text::faded(gpui::black().into(), 0.18));
        pt.rect(r, tm::CARD_RADIUS, p.popup);
        pt.stroke(r, tm::CARD_RADIUS, 1.0, p.divider);
        let inner = r.shrink2(v2(pad, pad));
        let mut y = inner.top();
        if let Some(item) = preview {
            let area = Rect::from_min_size(v2(inner.left(), y), v2(inner.width(), picture));
            pt.clipped(area, |pt| paint::icon(self, pt, ic, area, item, tm::PREVIEW, p.popup));
            y += picture + pad;
        }
        pt.clipped(inner, |pt| {
            for l in &lines {
                let lh = pt.line_height(l.size);
                let color: Rgba = if l.secondary { p.text_secondary } else { p.text };
                pt.text(v2(inner.left(), y + lh / 2.0), Align::Left, &l.text, l.size, color);
                y += lh;
            }
        });
    }
}

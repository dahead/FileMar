//! The timeline's time axis: up to three rows of calendar units, coarsest first, only those whose units have room
//! at the current zoom. The top row names whole units ("March 2026") and its label of the unit at the view's start
//! edge stays pinned there until the next one pushes it away; its boundaries run as quiet lines across the band
//! (year lines when years show). Every gap marker names its length in the finest row and "today" is marked; these
//! labels come first, tick labels only where they do not collide. Boundaries are only looked for where time is
//! linear: inside clusters, columns and short gaps, never inside a cut gap.

use super::super::FileList;
use super::super::geom::{Rect, V2, v2};
use super::super::text::{Painter, Size, faded};
use super::{Hit, Timeline};
use crate::theme::timeline as tm;
use filemar_core::i18n::t;
use filemar_core::timeline::Level;
use filemar_core::timeline::calendar::{self, Style};
use filemar_core::timeline::layout::{BlockKind, UNDATED};

/// The units the axis has rows for, finest first, with their average length in seconds.
const UNITS: [(Level, f64); 6] = [
    (Level::Minute, 60.0),
    (Level::Hour, 3600.0),
    (Level::Day, 86_400.0),
    (Level::Month, 2_629_746.0),
    (Level::Year, 31_556_952.0),
    (Level::Decade, 315_569_520.0),
];

/// Width of a vertical axis column for `unit`'s tick labels.
fn column_width(unit: Level) -> f32 {
    match unit {
        Level::Day => 30.0,
        Level::Month => 84.0,
        Level::Hour | Level::Minute => 46.0,
        _ => 50.0,
    }
}

/// The axis' label under window point `p`: the time range it names.
pub(super) fn label_at(tl: &Timeline, p: V2) -> Option<Hit> {
    tl.labels.iter().find(|(r, ..)| r.contains(p)).map(|&(_, a, b)| Hit::Label(a, b))
}

impl FileList {
    /// The rows the view needs: from the finest unit whose average spacing has room, up to two coarser ones.
    fn timeline_rows(&self, x0: f32, x1: f32) -> Vec<Level> {
        let l = &self.timeline.layout;
        let (mut width, mut seconds) = (0.0f64, 0.0f64);
        for i in l.visible(x0, x1) {
            let b = l.blocks[i];
            let linear = !matches!(b.kind, BlockKind::Gap { marker: true } | BlockKind::Today);
            if linear && b.t0 != UNDATED && b.t1 > b.t0 {
                width += f64::from(b.x1 - b.x0);
                seconds += (b.t1 - b.t0) as f64;
            }
        }
        if seconds <= 0.0 {
            // Only single moments in view: the unit of the zoom itself.
            (width, seconds) = (self.timeline.zoom, 1.0);
        }
        let per_second = width / seconds;
        let spacing = f64::from(if self.timeline.frame.vertical { tm::ROW_SPACING_V } else { tm::ROW_SPACING_H });
        let finest = UNITS.iter().position(|&(_, s)| s * per_second >= spacing).unwrap_or(UNITS.len() - 1);
        let top = (finest + 3).min(UNITS.len());
        UNITS[finest..top].iter().rev().map(|&(u, _)| u).collect()
    }

    pub(super) fn timeline_paint_axis(&mut self, pt: &mut Painter, buf: &mut String) {
        let mut labels = std::mem::take(&mut self.timeline.labels);
        labels.clear();
        let tl = &self.timeline;
        let (f, off, len) = (tl.frame, tl.offset(&self.scroll), tl.layout.length);
        let p = self.palette;
        let Some(ws) = tl.groups.week_start.filter(|_| tl.groups.span().is_some()) else {
            self.timeline.labels = labels;
            return;
        };
        let (x0, x1) = self.timeline_visible();
        let rows = self.timeline_rows(x0, x1);
        let format = filemar_core::datetime::current();
        let small = pt.line_height(Size::Small);
        let s_of = |t: i64| f.screen_along(tl.layout.x_of(t), off, len);
        let (edge0, edge1) = if f.vertical { (f.band.top(), f.band.bottom()) } else { (f.band.left(), f.band.right()) };
        // Each row's track: (start, end) across the axis.
        let mut tracks = Vec::with_capacity(rows.len());
        if f.vertical {
            let mut right = f.axis.right() - tm::LABEL_PAD;
            for &u in rows.iter().skip(1).rev() {
                tracks.push((right - column_width(u), right));
                right -= column_width(u);
            }
            tracks.push((f.axis.left() + tm::LABEL_PAD, right));
            tracks.reverse();
        } else {
            for r in 0..rows.len() {
                let top = f.axis.top() + 3.0 + r as f32 * tm::AXIS_ROW;
                tracks.push((top, top + tm::AXIS_ROW));
            }
        }
        let line_color = faded(p.divider, 0.8);
        // Gap lengths and "today" first: they always get their place in the finest row.
        let mut taken: Vec<(f32, f32)> = Vec::new();
        let finest = tracks.last().copied();
        if let Some((c0, c1)) = finest {
            for c in tl.painted.iter().filter(|c| matches!(c.hit, Hit::Gap(_))) {
                calendar::duration(c.t0, c.t1, buf);
                let mid = if f.vertical { c.rect.center().y } else { c.rect.center().x };
                taken.push(axis_text(pt, &f, buf, mid, (c0, c1), faded(p.text_secondary, 0.9)));
            }
            let now = filemar_core::datetime::now();
            if let Some((first, last)) = tl.groups.span()
                && now >= first
                && (now <= last || tl.layout.blocks.last().is_some_and(|b| b.kind == BlockKind::Today))
            {
                let s = s_of(now);
                if s >= edge0 && s <= edge1 {
                    let line = if f.vertical {
                        Rect::from_min_max(v2(f.band.left(), s - 0.75), v2(f.band.right(), s + 0.75))
                    } else {
                        Rect::from_min_max(v2(s - 0.75, f.band.top()), v2(s + 0.75, f.band.bottom()))
                    };
                    pt.rect(line, 0.0, faded(p.accent, 0.7));
                    taken.push(axis_text(pt, &f, t("timeline.today"), s, (c0, c1), p.accent));
                }
            }
        }
        let edge_at = tl.layout.time_at(f.along_at(f.band.min, off, len));
        let mut cands: Vec<(f32, f32, i64, i64)> = Vec::new();
        for (r, &unit) in rows.iter().enumerate() {
            let (c0, c1) = tracks[r];
            let top_row = r == 0;
            let style = if top_row && (!f.vertical || rows.len() < 3) { Style::Context } else { Style::Tick };
            let width = |pt: &mut Painter, buf: &str| {
                if f.vertical { small } else { f32::from(pt.shape(buf, Size::Small, p.text).width()) }
            };
            // A unit's label sits at its visual start: its left end, or (newest on top) its newer end.
            let ends = |at: i64, next: i64| {
                let (sa, sn) = (s_of(at), s_of(next));
                if f.vertical { (sn, sa) } else { (sa, sn) }
            };
            cands.clear();
            // The top row's unit at the view's start edge stays there until the next one pushes it away.
            let pinned = top_row.then(|| calendar::floor(edge_at, unit, ws));
            if let Some(at) = pinned {
                let next = calendar::next(at, unit, ws);
                let (start, end) = ends(at, next);
                calendar::label(at, unit, style, &format, ws, buf);
                let w = width(pt, buf);
                let from = (start.max(edge0) + tm::LABEL_PAD).min(end - w - tm::LABEL_PAD);
                cands.push((from, w, at, next));
            }
            let mut last_b = i64::MIN;
            let mut ticks = 0;
            for i in tl.layout.visible(x0, x1) {
                let b = tl.layout.blocks[i];
                let linear = !matches!(b.kind, BlockKind::Gap { marker: true } | BlockKind::Today);
                if !linear || b.t0 == UNDATED {
                    continue;
                }
                let mut at = calendar::floor(b.t0, unit, ws);
                if at < b.t0 {
                    at = calendar::next(at, unit, ws);
                }
                while at <= b.t1 && ticks < tm::MAX_TICKS {
                    ticks += 1;
                    let next = calendar::next(at, unit, ws);
                    if at > last_b {
                        last_b = at;
                        let sa = s_of(at);
                        if sa > edge0 && sa < edge1 {
                            let (line, tick) = if f.vertical {
                                (
                                    Rect::from_min_max(v2(f.band.left(), sa - 0.5), v2(f.band.right(), sa + 0.5)),
                                    Rect::from_min_size(v2(c1 - 4.0, sa - 0.5), v2(4.0, 1.0)),
                                )
                            } else {
                                (
                                    Rect::from_min_max(v2(sa - 0.5, f.band.top()), v2(sa + 0.5, f.band.bottom())),
                                    Rect::from_min_size(v2(sa - 0.5, c1 - 4.0), v2(1.0, 4.0)),
                                )
                            };
                            if top_row {
                                pt.rect(line, 0.0, line_color);
                            }
                            pt.rect(tick, 0.0, p.divider);
                        }
                        if Some(at) != pinned {
                            let (start, end) = ends(at, next);
                            if start.max(end) > edge0 && start.min(end) < edge1 {
                                calendar::label(at, unit, style, &format, ws, buf);
                                cands.push((start + tm::LABEL_PAD, width(pt, buf), at, next));
                            }
                        }
                    }
                    at = next;
                }
            }
            cands.sort_by(|a, b| a.0.total_cmp(&b.0));
            let finest_row = r + 1 == rows.len();
            let mut last_end = f32::MIN;
            for &(from, w, at, next) in &cands {
                let to = from + w;
                let collides =
                    finest_row && taken.iter().any(|&(a, z)| from < z + tm::LABEL_GAP && to > a - tm::LABEL_GAP);
                if from < last_end + tm::LABEL_GAP || collides || to <= edge0 || from >= edge1 {
                    continue;
                }
                calendar::label(at, unit, style, &format, ws, buf);
                let hovered = tl.hovered == Some(Hit::Label(at, next));
                let color = if hovered {
                    p.accent
                } else if top_row {
                    p.text
                } else {
                    p.text_secondary
                };
                labels.push((place_label(pt, &f, buf, from, (c0, c1), color), at, next));
                last_end = to;
            }
        }
        let edge = if f.vertical {
            Rect::from_min_max(v2(f.axis.right() - 1.0, f.axis.top()), f.axis.max)
        } else {
            Rect::from_min_max(v2(f.axis.left(), f.axis.bottom() - 1.0), f.axis.max)
        };
        pt.rect(edge, 0.0, p.divider);
        self.timeline.labels = labels;
    }
}

/// Paints `text` centered on `mid` along the axis in the track `c0..c1`; returns its extent along the axis.
fn axis_text(
    pt: &mut Painter,
    f: &super::Frame,
    text: &str,
    mid: f32,
    track: (f32, f32),
    color: gpui::Rgba,
) -> (f32, f32) {
    let line = pt.shape(text, Size::Small, color);
    let w = if f.vertical { pt.line_height(Size::Small) } else { f32::from(line.width()) };
    let from = mid - w / 2.0;
    if f.vertical {
        pt.line(&line, track.0, mid, Size::Small);
    } else {
        pt.line(&line, from, (track.0 + track.1) / 2.0, Size::Small);
    }
    (from, from + w)
}

/// Paints a tick label starting at `from` along the axis in the track; returns its hot rectangle.
fn place_label(
    pt: &mut Painter,
    f: &super::Frame,
    text: &str,
    from: f32,
    track: (f32, f32),
    color: gpui::Rgba,
) -> Rect {
    let line = pt.shape(text, Size::Small, color);
    let (w, h) = (f32::from(line.width()), pt.line_height(Size::Small));
    if f.vertical {
        let y = from + h / 2.0;
        pt.line(&line, track.0, y, Size::Small);
        Rect::from_min_size(v2(track.0 - 2.0, from - 2.0), v2(w.min(track.1 - track.0) + 4.0, h + 4.0))
    } else {
        let y = (track.0 + track.1) / 2.0;
        pt.line(&line, from, y, Size::Small);
        Rect::from_min_size(v2(from - 2.0, y - h / 2.0 - 2.0), v2(w + 4.0, h + 4.0))
    }
}

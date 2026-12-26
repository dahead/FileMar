//! The day list right of the years (left out where the view is too narrow): on top the selected days and how many
//! files changed on them, below them those files newest first, each with a swatch of its file class, its name, the
//! folder it lies in below the shown folder, its date and its size. The rows stand for their files like the list's
//! own rows: selection, context menu, double click (on the folder line: browse there), drag. The wheel scrolls it.

use super::Calendar;
use super::Spot;
use crate::theme::{self as ts, CalendarColors};
use filemar_fs::listing::Ext;
use filemar_fs::time::Timestamp;
use filemar_fs::tree::FileClass;
use filemar_i18n::t;
use filemar_ui_base::format::{size_human, thousands};
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::{Align, Painter, Size};
use filemar_view::paint::{ItemPlace, ItemState, background};
use filemar_view::view_cx::ViewRead;

/// The day list's part of the view and how far its rows are scrolled.
#[derive(Default)]
pub(super) struct DayRows {
    area: Rect,
    scroll: f32,
}

impl DayRows {
    /// Splits `area` into the years and the list of `rows` rows (left out where the view is too narrow); returns
    /// the years' part.
    pub(super) fn place(&mut self, area: Rect, rows: usize) -> Rect {
        let width = (area.width() * ts::LIST_SHARE).clamp(ts::LIST_MIN, ts::LIST_MAX);
        if area.width() - width - ts::LIST_GAP < ts::CHART_MIN {
            self.area = Rect::default();
            return area;
        }
        let list = Rect::from_min_max(v2(area.right() - width, area.top()), area.max);
        self.area = list;
        let chart = Rect::from_min_max(area.min, v2(list.left() - ts::LIST_GAP, area.bottom()));
        let rows = rows as f32 * ts::LIST_ROW;
        let body = self.body().height();
        self.scroll = self.scroll.clamp(0.0, (rows - body).max(0.0));
        chart
    }

    pub(super) fn area(&self) -> Rect {
        self.area
    }

    pub(super) fn reset_scroll(&mut self) {
        self.scroll = 0.0;
    }

    /// The scrolling part of the list, below its head and the divider.
    pub(super) fn body(&self) -> Rect {
        let list = self.area;
        Rect::from_min_max(v2(list.left(), list.top() + ts::LIST_HEAD + 1.0), list.max)
    }

    /// Row `k`'s rectangle (outside the body where it is scrolled away).
    pub(super) fn row_rect(&self, k: usize) -> Rect {
        let body = self.body();
        let top = body.top() + k as f32 * ts::LIST_ROW - self.scroll;
        Rect::from_min_size(v2(body.left(), top), v2(body.width(), ts::LIST_ROW))
    }

    /// The row under `p` and whether `p` is in its lower half.
    fn row_at(&self, p: V2) -> Option<(usize, bool)> {
        let body = self.body();
        if !body.contains(p) {
            return None;
        }
        let k = ((p.y - body.top() + self.scroll) / ts::LIST_ROW).floor() as usize;
        Some((k, p.y - self.row_rect(k).top() > ts::LIST_ROW / 2.0))
    }

    /// The first row in view.
    fn first(&self) -> usize {
        (self.scroll / ts::LIST_ROW).floor() as usize
    }

    /// The wheel moved by `dy` pixels over `p`: over the list it scrolls; returns whether it did.
    pub(super) fn wheel(&mut self, p: V2, dy: f32) -> bool {
        let over = self.area.contains(p);
        if over {
            self.scroll -= dy;
        }
        over
    }
}

impl Calendar {
    /// The row under `p`: its folder line where the file lies in a subfolder, else the row.
    pub(super) fn row_spot(&self, p: V2) -> Option<Spot> {
        let (k, lower) = self.rows.row_at(p)?;
        let file = *self.days.files().get(k)?;
        let table = self.list_table()?;
        Some(if lower && !table.file(file).folder().is_root() { Spot::Folder(k) } else { Spot::Row(k) })
    }

    pub(super) fn paint_calendar_list(&self, vcx: &ViewRead<'_>, pt: &mut Painter, colors: &CalendarColors) {
        let list = self.rows.area();
        if list.width() <= 0.0 {
            return;
        }
        let body = self.rows.body();
        pt.rect(Rect::from_min_size(v2(list.left(), body.top() - 1.0), v2(list.width(), 1.0)), 0.0, colors.divider);
        self.paint_calendar_head(pt, colors);
        let note = match (self.days.range(), self.days.files().is_empty()) {
            (None, _) => Some(t("calendar.pick_day")),
            (Some(_), true) if self.slot.job().range_running() => Some(t("calendar.reading")),
            (Some(_), true) => Some(t("calendar.no_files")),
            _ => None,
        };
        if let Some(note) = note {
            let at = v2(body.center().x, body.top() + ts::LIST_ROW / 2.0);
            pt.text(at, Align::Center, note, Size::Small, colors.text_dim);
            return;
        }
        let Some(table) = self.list_table().cloned() else { return };
        let now = Timestamp::now();
        let format = vcx.date_format();
        let (mut buf, mut folder) = (String::new(), String::new());
        let root_name = table.root().file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
        pt.clipped(body, |pt| {
            for (k, &file) in self.days.files().iter().enumerate().skip(self.rows.first()) {
                let row = self.rows.row_rect(k);
                if row.top() >= body.bottom() {
                    break;
                }
                let st = ItemState {
                    selected: self.row_selected(vcx, k),
                    hovered: matches!(self.hover.hovered(), Some(Spot::Row(h) | Spot::Folder(h)) if h == k),
                    ..ItemState::default()
                };
                let skin = background(pt, ItemPlace::Row(row.shrink2(v2(2.0, 1.0))), st, vcx.core.palette());
                let quiet = if skin.ground.is_some() { skin.quiet_ink } else { colors.text_dim };
                let f = table.file(file);
                let (top, bottom) = (row.top() + ts::LIST_ROW * 0.32, row.top() + ts::LIST_ROW * 0.7);
                let left = row.left() + ts::TEXT_PAD;
                let swatch = Rect::from_center_size(v2(left + ts::SWATCH / 2.0, top), v2(ts::SWATCH, ts::SWATCH));
                let class = FileClass::of(Ext::of_name(table.name(file)).as_ref());
                pt.rect(swatch, 2.0, filemar_view::class_color::class_color(class, vcx.core.palette().brightness));
                let (left, right) = (swatch.right() + ts::TEXT_PAD, row.right() - ts::TEXT_PAD);
                format.write(f.date(self.kind), now, &mut buf);
                let date_w = pt.text(v2(right, top), Align::Right, &buf, Size::Small, quiet);
                size_human(f.size(), &mut buf);
                let size_w = pt.text(v2(right, bottom), Align::Right, &buf, Size::Small, quiet);
                let room = right - left - date_w - ts::TEXT_PAD;
                if room >= ts::TEXT_MIN {
                    let (line, _) = pt.name_line(
                        table.name(file),
                        if skin.ground.is_some() { skin.ink } else { colors.text },
                        room,
                    );
                    pt.line(&line, left, top, Size::Body);
                }
                table.folder_below_root(f.folder(), &mut folder);
                let (name, link) = if f.folder().is_root() { (&*root_name, false) } else { (folder.as_str(), true) };
                let on = link && self.hover.is_hovered(Spot::Folder(k));
                let room = right - left - size_w - ts::TEXT_PAD;
                if room >= ts::TEXT_MIN {
                    let color = if on { vcx.core.palette().accent } else { quiet };
                    let (line, _) = pt.name_line_in(name, Size::Small, color, room);
                    pt.line(&line, left, bottom, Size::Small);
                }
            }
        });
    }

    /// The head: the selected days and how many files changed on them, with their size.
    fn paint_calendar_head(&self, pt: &mut Painter, colors: &CalendarColors) {
        let (Some(days), Some(table)) = (self.days.range(), self.slot.model()) else { return };
        let list = self.rows.area();
        let format = filemar_ui_base::format::date_format();
        let (mut text, mut other) = (String::new(), String::new());
        format.write_date(days.first().start(), &mut text);
        if days.last() != days.first() {
            format.write_date(days.last().start(), &mut other);
            text.push_str(" – ");
            text.push_str(&other);
        }
        let left = list.left() + ts::TEXT_PAD;
        let room = list.width() - 2.0 * ts::TEXT_PAD;
        let (line, _) = pt.name_line_in(&text, Size::Map, colors.text, room);
        pt.line(&line, left, list.top() + ts::LIST_HEAD * 0.32, Size::Map);
        let sum = table.counts(self.kind).sum(days);
        other.clear();
        thousands(sum.files, &mut other);
        text = filemar_i18n::tn!("space.files", sum.files as usize, other);
        size_human(sum.bytes, &mut other);
        text.push_str("  ·  ");
        text.push_str(&other);
        pt.text(v2(left, list.top() + ts::LIST_HEAD * 0.74), Align::Left, &text, Size::Small, colors.text_dim);
    }
}

//! The day list right of the years (left out where the view is too narrow): on top the selected days and how many
//! files changed on them, below them those files newest first, each with a swatch of its file class, its name, the
//! folder it lies in below the shown folder, its date and its size. The rows stand for their files like the list's
//! own rows: selection, context menu, double click (on the folder line: browse there), drag. The wheel scrolls it.

use super::super::FileList;
use super::super::format::{size_human, thousands};
use super::super::geom::{Rect, V2, v2};
use super::super::paint::{ItemState, background};
use super::super::text::{Align, Painter, Size};
use super::Spot;
use crate::theme::calendar::{self as ts, CalendarColors};
use filemar_core::calendar::days;
use filemar_core::i18n::t;
use filemar_core::scape::class::FileClass;

impl FileList {
    /// Splits the view into the years and the day list; returns the years' part.
    pub(super) fn calendar_list_place(&mut self) -> Rect {
        let area = self.views.calendar.area;
        let width = (area.width() * ts::LIST_SHARE).clamp(ts::LIST_MIN, ts::LIST_MAX);
        if area.width() - width - ts::LIST_GAP < ts::CHART_MIN {
            self.views.calendar.list_area = Rect::default();
            return area;
        }
        let list = Rect::from_min_max(v2(area.right() - width, area.top()), area.max);
        self.views.calendar.list_area = list;
        let chart = Rect::from_min_max(area.min, v2(list.left() - ts::LIST_GAP, area.bottom()));
        let rows = self.views.calendar.files.len() as f32 * ts::LIST_ROW;
        let body = self.calendar_list_body().height();
        self.views.calendar.list_scroll = self.views.calendar.list_scroll.clamp(0.0, (rows - body).max(0.0));
        chart
    }

    /// The scrolling part of the list, below its head and the divider.
    fn calendar_list_body(&self) -> Rect {
        let list = self.views.calendar.list_area;
        Rect::from_min_max(v2(list.left(), list.top() + ts::LIST_HEAD + 1.0), list.max)
    }

    /// Row `k`'s rectangle (outside the body where it is scrolled away).
    pub(super) fn calendar_row_rect(&self, k: usize) -> Rect {
        let body = self.calendar_list_body();
        let top = body.top() + k as f32 * ts::LIST_ROW - self.views.calendar.list_scroll;
        Rect::from_min_size(v2(body.left(), top), v2(body.width(), ts::LIST_ROW))
    }

    /// The row under `p`: its folder line where the file lies in a subfolder, else the row.
    pub(super) fn calendar_row_spot(&self, p: V2) -> Option<Spot> {
        let body = self.calendar_list_body();
        if !body.contains(p) {
            return None;
        }
        let k = ((p.y - body.top() + self.views.calendar.list_scroll) / ts::LIST_ROW).floor() as usize;
        let file = *self.views.calendar.files.get(k)?;
        let table = self.calendar_list_table()?;
        let lower = p.y - self.calendar_row_rect(k).top() > ts::LIST_ROW / 2.0;
        Some(if lower && table.files[file as usize].folder != 0 { Spot::Folder(k) } else { Spot::Row(k) })
    }

    /// The wheel moved by `dy` pixels over `p`: over the list it scrolls; returns whether it did.
    pub(super) fn calendar_list_wheel(&mut self, p: V2, dy: f32) -> bool {
        let over = self.views.calendar.list_area.contains(p);
        if over {
            self.views.calendar.list_scroll -= dy;
        }
        over
    }

    pub(super) fn paint_calendar_list(&self, pt: &mut Painter, colors: &CalendarColors) {
        let list = self.views.calendar.list_area;
        if list.width() <= 0.0 {
            return;
        }
        let body = self.calendar_list_body();
        pt.rect(Rect::from_min_size(v2(list.left(), body.top() - 1.0), v2(list.width(), 1.0)), 0.0, colors.divider);
        self.paint_calendar_head(pt, colors);
        let cal = &*self.views.calendar;
        let note = match (cal.range, cal.files.is_empty()) {
            (None, _) => Some(t("calendar.pick_day")),
            (Some(_), true) if cal.scan.range_running() => Some(t("calendar.reading")),
            (Some(_), true) => Some(t("calendar.no_files")),
            _ => None,
        };
        if let Some(note) = note {
            let at = v2(body.center().x, body.top() + ts::LIST_ROW / 2.0);
            pt.text(at, Align::Center, note, Size::Small, colors.text_dim);
            return;
        }
        let Some(table) = self.calendar_list_table().cloned() else { return };
        let now = filemar_core::dir_reader::unix_secs(std::time::SystemTime::now());
        let format = filemar_core::datetime::current();
        let (mut buf, mut folder) = (String::new(), String::new());
        let root_name = table.root.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
        pt.clipped(body, |pt| {
            let first = (cal.list_scroll / ts::LIST_ROW).floor() as usize;
            for (k, &file) in cal.files.iter().enumerate().skip(first) {
                let row = self.calendar_row_rect(k);
                if row.top() >= body.bottom() {
                    break;
                }
                let st = ItemState {
                    selected: self.calendar_row_selected(k),
                    hovered: matches!(cal.hovered, Some(Spot::Row(h) | Spot::Folder(h)) if h == k),
                    ..ItemState::default()
                };
                background(pt, row.shrink2(v2(2.0, 1.0)), st, self.core.palette);
                let f = &table.files[file as usize];
                let (top, bottom) = (row.top() + ts::LIST_ROW * 0.32, row.top() + ts::LIST_ROW * 0.7);
                let left = row.left() + ts::TEXT_PAD;
                let swatch = Rect::from_center_size(v2(left + ts::SWATCH / 2.0, top), v2(ts::SWATCH, ts::SWATCH));
                let class = FileClass::of_name(table.name(file));
                pt.rect(swatch, 2.0, crate::theme::scape::class_color(class, self.core.palette.dark));
                let (left, right) = (swatch.right() + ts::TEXT_PAD, row.right() - ts::TEXT_PAD);
                format.write(f.date(cal.kind), now, &mut buf);
                let date_w = pt.text(v2(right, top), Align::Right, &buf, Size::Small, colors.text_dim);
                size_human(f.size, &mut buf);
                let size_w = pt.text(v2(right, bottom), Align::Right, &buf, Size::Small, colors.text_dim);
                let room = right - left - date_w - ts::TEXT_PAD;
                if room >= ts::TEXT_MIN {
                    let (line, _) = pt.name_line(table.name(file), colors.text, room);
                    pt.line(&line, left, top, Size::Body);
                }
                table.folder_below_root(f.folder, &mut folder);
                let (name, link) = if f.folder == 0 { (&*root_name, false) } else { (folder.as_str(), true) };
                let on = link && cal.hovered == Some(Spot::Folder(k));
                let room = right - left - size_w - ts::TEXT_PAD;
                if room >= ts::TEXT_MIN {
                    let color = if on { self.core.palette.accent } else { colors.text_dim };
                    let (line, _) = pt.name_line_in(name, Size::Small, color, room);
                    pt.line(&line, left, bottom, Size::Small);
                }
            }
        });
    }

    /// The head: the selected days and how many files changed on them, with their size.
    fn paint_calendar_head(&self, pt: &mut Painter, colors: &CalendarColors) {
        let cal = &*self.views.calendar;
        let (Some((from, to)), Some(table)) = (cal.range, cal.table.as_deref()) else { return };
        let list = cal.list_area;
        let format = filemar_core::datetime::current();
        let (mut text, mut other) = (String::new(), String::new());
        format.write_date(days::start(from), &mut text);
        if to != from {
            format.write_date(days::start(to), &mut other);
            text.push_str(" – ");
            text.push_str(&other);
        }
        let left = list.left() + ts::TEXT_PAD;
        let room = list.width() - 2.0 * ts::TEXT_PAD;
        let (line, _) = pt.name_line_in(&text, Size::Map, colors.text, room);
        pt.line(&line, left, list.top() + ts::LIST_HEAD * 0.32, Size::Map);
        let (files, bytes) = table.counts(cal.kind).sum(from, to);
        other.clear();
        thousands(files, &mut other);
        text = filemar_core::tn!("space.files", files as usize, other);
        size_human(bytes, &mut other);
        text.push_str("  ·  ");
        text.push_str(&other);
        pt.text(v2(left, list.top() + ts::LIST_HEAD * 0.74), Align::Left, &text, Size::Small, colors.text_dim);
    }
}

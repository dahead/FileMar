//! Keys of the timeline, taken before the list's own and the window's shortcuts. The arrows along the axis go from
//! card to card through time (a cluster is one stop and selects all its files), the arrows across it walk the lanes
//! of a column; Shift extends the selection through time, Ctrl moves only the cursor. PageUp / PageDown pan by a
//! view, Home / End go to the oldest / newest item, T to today, + / − zoom around the middle, Enter on a cluster
//! zooms it to fit. Back / Forward through the jumps are the window's commands (`timeline_go`).

use super::super::FileList;
use crate::theme::timeline as tm;
use filemar_core::timeline::layout::BlockKind;
use gpui::{Context, Keystroke, Modifiers};

/// A step of the arrows: along the axis (towards newer or older) or across it (to the next or previous lane).
#[derive(Clone, Copy, PartialEq)]
enum Step {
    Along(i32),
    Across(i32),
}

impl FileList {
    /// Handles a key in the timeline; returns whether it was taken.
    pub(in crate::list) fn timeline_key_down(&mut self, ks: &Keystroke, cx: &mut Context<Self>) -> bool {
        let m = ks.modifiers;
        let command = m.control || m.platform;
        let plain = !command && !m.alt && !m.shift;
        let vertical = self.timeline.frame.vertical;
        let step = match ks.key.as_str() {
            "left" if vertical => Some(Step::Across(-1)),
            "right" if vertical => Some(Step::Across(1)),
            "up" if vertical => Some(Step::Along(1)),
            "down" if vertical => Some(Step::Along(-1)),
            "left" => Some(Step::Along(-1)),
            "right" => Some(Step::Along(1)),
            "up" => Some(Step::Across(-1)),
            "down" => Some(Step::Across(1)),
            _ => None,
        };
        if let Some(step) = step {
            // Alt+arrows are the window's commands (back, forward, up).
            if m.alt {
                return false;
            }
            self.timeline_step(step, m, cx);
            return true;
        }
        match ks.key.as_str() {
            "pageup" | "pagedown" if !m.alt => {
                let page = self.timeline.frame.along() * tm::PAGE_SHARE;
                self.timeline_scroll_by(if ks.key == "pageup" { -page } else { page }, true);
                cx.notify();
                true
            }
            "home" | "end" if !m.alt => {
                self.timeline_end(ks.key == "end", m, cx);
                true
            }
            "t" if plain && !self.type_ahead.typing() => {
                self.timeline_today(cx);
                true
            }
            "+" | "=" | "-" if !command && !m.alt => {
                self.timeline_zoom(ks.key != "-", cx);
                true
            }
            "enter" if plain => self.timeline_enter(cx),
            _ => false,
        }
    }

    /// The position in the time order the arrows start from: the cursor, else the item nearest the view's middle.
    fn timeline_start_pos(&self) -> Option<usize> {
        if let Some(pos) = self.sel.cursor.and_then(|item| self.timeline_pos_of(item)) {
            return Some(pos);
        }
        let tl = &self.timeline;
        let (x0, x1) = self.timeline_visible();
        let mid = (x0 + x1) / 2.0;
        let blocks = &tl.layout.blocks;
        tl.layout
            .visible(x0, x1)
            .filter(|&i| blocks[i].count > 0)
            .min_by(|&a, &b| {
                let d = |i: usize| ((blocks[i].x0 + blocks[i].x1) / 2.0 - mid).abs();
                d(a).total_cmp(&d(b))
            })
            .map(|i| blocks[i].first as usize)
    }

    fn timeline_step(&mut self, step: Step, m: Modifiers, cx: &mut Context<Self>) {
        let Some(pos) = self.timeline_start_pos() else { return };
        let had_cursor = self.sel.cursor.is_some();
        let l = &self.timeline.layout;
        let Some(bi) = l.block_of(pos) else { return };
        let lane = self.timeline_shown(pos).map_or(0, |(_, lane)| lane);
        let target = if !had_cursor {
            Some(bi)
        } else {
            match step {
                Step::Along(dir) => {
                    // The next block with items that way (gaps and "today" hold none).
                    let mut j = bi as isize;
                    loop {
                        j += dir as isize;
                        match l.blocks.get(j as usize) {
                            Some(b) if j >= 0 && b.count > 0 => break Some(j as usize),
                            Some(_) if j >= 0 => {}
                            _ => break None,
                        }
                    }
                }
                Step::Across(dir) => {
                    let b = l.blocks[bi];
                    match b.kind {
                        BlockKind::Column { shown } => {
                            let next = lane as i64 + i64::from(dir);
                            if (0..i64::from(shown)).contains(&next) {
                                return self.timeline_move_cursor(b.first as usize + next as usize, m, cx);
                            }
                            None
                        }
                        _ => None,
                    }
                }
            }
        };
        let Some(j) = target else { return };
        let b = self.timeline.layout.blocks[j];
        match b.kind {
            BlockKind::Column { shown } if shown > 0 => {
                let keep = if had_cursor { lane.min(shown - 1) } else { 0 };
                self.timeline_move_cursor(b.first as usize + keep as usize, m, cx);
            }
            _ => {
                // A cluster is one stop: all its files.
                let command = m.control || m.platform;
                self.timeline_select_range(b.positions(), command, m.shift);
                self.keyboard_focus = true;
                self.timeline.followed = None;
                cx.notify();
            }
        }
    }

    /// Moves the cursor to position `pos` of the time order, selecting as the modifiers say.
    fn timeline_move_cursor(&mut self, pos: usize, m: Modifiers, cx: &mut Context<Self>) {
        self.type_ahead.reset();
        let item = self.timeline_item(pos);
        let command = m.control || m.platform;
        if m.shift {
            self.sel.select_range(&self.timeline.by_time, pos, command);
        } else if command {
            self.sel.cursor = Some(item);
        } else {
            self.sel.select_only(item);
        }
        self.keyboard_focus = true;
        cx.notify();
    }

    /// Home / End: the oldest or newest item, moved to the middle of the view.
    fn timeline_end(&mut self, newest: bool, m: Modifiers, cx: &mut Context<Self>) {
        let g = &self.timeline.groups;
        if g.is_empty() {
            return;
        }
        let dated = g.dated();
        let pos = match (newest, dated.is_empty()) {
            (true, _) => g.len() - 1,
            (false, false) => dated.start,
            (false, true) => 0,
        };
        let t = (!dated.is_empty() && pos >= dated.start).then(|| g.times[pos]);
        self.timeline_move_cursor(pos, m, cx);
        if let Some(t) = t {
            // The jump itself brings it into view, not the cursor's following.
            self.timeline.followed = self.sel.cursor;
            self.timeline_center_on(t, cx);
        }
    }

    /// Enter on a cluster zooms it to fit; on a file it opens (the window's command).
    fn timeline_enter(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(pos) = self.sel.cursor.and_then(|item| self.timeline_pos_of(item)) else { return false };
        let l = &self.timeline.layout;
        let Some(b) = l.block_of(pos).map(|i| l.blocks[i]) else { return false };
        if !matches!(b.kind, BlockKind::Cluster { .. }) {
            return false;
        }
        self.timeline_fit_range(b.t0, b.t1, cx);
        true
    }
}

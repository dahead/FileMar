//! Keys on the metro map. The arrow key pointing deeper (Down top to bottom, Right left to right) goes to the main
//! child, the opposite one to the parent station, the other two to the neighboring siblings; Page Down and End go
//! along the line to its terminus, Page Up and Home to the top station. The first key starts at "YOU". Shift adds
//! the station to the selection, Ctrl moves only the focus and Ctrl+Space toggles the focused station. Type-ahead
//! jumps to the next station whose name starts with the typed text; Esc lets the picked stations go. Enter (Open),
//! Alt+Up and the other commands are the window's. Tab moves the keyboard to the departures board, where the list's
//! own keys work on its rows, and Shift+Tab back to the map.

use super::super::FileList;
use filemar_core::metro::Orientation;
use filemar_core::scape::scan::NONE;
use gpui::{Context, Keystroke, Modifiers};

#[derive(Clone, Copy)]
enum Step {
    Deeper,
    Up,
    Previous,
    Next,
    Terminus,
    Top,
}

impl FileList {
    /// A key went down on the metro map; returns whether it was taken.
    pub(in crate::list) fn metro_key_down(&mut self, ks: &Keystroke, cx: &mut Context<Self>) -> bool {
        let m = ks.modifiers;
        if m.alt {
            return false;
        }
        let command = m.control || m.platform;
        if ks.key == "tab" && !command {
            let board = !m.shift;
            if self.views.metro.board.rect.is_none() || self.views.metro.board.focus == board {
                return false; // on to the window's next pane
            }
            self.views.metro.board.focus = board;
            self.core.keyboard_focus = true;
            if let Some(item) = self.core.sel.cursor.filter(|_| board) {
                self.core.scroll.to_item = Some(item);
            }
            cx.notify();
            return true;
        }
        if self.views.metro.board.has_keys() {
            return false;
        }
        if ks.key == "escape" && !command && !m.shift {
            if self.metro_drop_picks() {
                cx.notify();
                return true;
            }
            return false;
        }
        self.metro_sync_items();
        if ks.key == "space" && command {
            if let Some(s) = self.views.metro.cursor_station() {
                self.metro_select(s, true, false);
                self.core.keyboard_focus = true;
                cx.notify();
            }
            return true;
        }
        let top_down = self.views.metro.orientation() == Orientation::TopDown;
        let step = match (ks.key.as_str(), top_down) {
            ("down", true) | ("right", false) => Step::Deeper,
            ("up", true) | ("left", false) => Step::Up,
            ("left", true) | ("up", false) => Step::Previous,
            ("right", true) | ("down", false) => Step::Next,
            ("pagedown" | "end", _) => Step::Terminus,
            ("pageup" | "home", _) => Step::Top,
            _ => return false,
        };
        if let Some(s) = self.metro_step(step) {
            self.metro_key_go(s, m, cx);
        }
        true
    }

    /// The station a key moves the focus to (without a focused station on the map: "YOU", else the top).
    fn metro_step(&self, step: Step) -> Option<u32> {
        let map = &self.views.metro.map;
        if map.stations.is_empty() {
            return None;
        }
        let Some(cur) = self.views.metro.cursor_station() else { return Some(self.views.metro.here.unwrap_or(0)) };
        let st = map.stations[cur as usize];
        let siblings = map.stations.get(st.parent as usize).map_or(0..0, |p| p.children());
        let found = match step {
            Step::Deeper => st.main,
            Step::Up => st.parent,
            Step::Previous if cur > siblings.start => cur - 1,
            Step::Next if cur + 1 < siblings.end => cur + 1,
            Step::Previous | Step::Next => NONE,
            Step::Terminus => {
                let mut s = cur;
                while map.stations[s as usize].main != NONE {
                    s = map.stations[s as usize].main;
                }
                s
            }
            Step::Top => 0,
        };
        (found != NONE && found != cur).then_some(found)
    }

    /// Moves the focus to station `s` from the keyboard: it alone is selected, Shift adds it, Ctrl only focuses it.
    pub(super) fn metro_key_go(&mut self, s: u32, m: Modifiers, cx: &mut Context<Self>) {
        if self.views.metro.map.stations[s as usize].node == NONE {
            return; // its folder is gone, the next paint builds the map without it
        }
        if m.control || m.platform {
            self.views.metro.cursor = Some(self.views.metro.map.stations[s as usize].node);
        } else {
            self.metro_select(s, false, m.shift);
        }
        self.core.keyboard_focus = true;
        self.views.metro.reveal(s);
        cx.notify();
    }

    /// Type-ahead on the map: the next station (after the focused one when `skip_current`) whose name starts with
    /// `prefix` (lowercase).
    pub(in crate::list) fn metro_type_ahead(&mut self, prefix: &str, skip_current: bool, cx: &mut Context<Self>) {
        let Some(tree) = self.views.metro.tree.clone() else { return };
        self.metro_sync_items();
        let map = &self.views.metro.map;
        let n = map.stations.len() as u32;
        if n == 0 {
            return;
        }
        let start = self.views.metro.cursor_station().map_or(0, |s| s + skip_current as u32);
        let found = (0..n).map(|k| (start + k) % n).find(|&s| {
            let node = map.stations[s as usize].node;
            if node == NONE {
                false
            } else if node == 0 {
                self.metro_top_name().to_lowercase().starts_with(prefix)
            } else {
                tree.lower(node).starts_with(prefix)
            }
        });
        if let Some(s) = found {
            self.metro_key_go(s, Modifiers::none(), cx);
        }
    }
}

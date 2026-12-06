//! Keys on the metro map. The arrow key pointing deeper (Down top to bottom, Right left to right) goes to the main
//! child, the opposite one to the parent station, the other two to the neighboring siblings; Page Down and End go
//! along the line to its terminus, Page Up and Home to the top station. The first key starts at "YOU". Shift adds
//! the station to the selection, Ctrl moves only the focus and Ctrl+Space toggles the focused station. Type-ahead
//! jumps to the next station whose name starts with the typed text; Esc lets the picked stations go. Enter (Open),
//! Alt+Up and the other commands are the window's. Tab moves the keyboard to the departures board, where the list's
//! own keys work on its rows, and Shift+Tab back to the map.

use super::plan::Plan;
use super::{Metro, top_name};
use filemar_core::keys::Key;
use filemar_fs::listing::SelectGesture;
use filemar_fs::tree::NONE;
use filemar_ui_base::axis::Orientation;
use filemar_ui_base::keys::Pressed;
use filemar_view::view_cx::ViewMut;
use gpui::{Keystroke, Modifiers};

#[derive(Clone, Copy)]
enum Step {
    Deeper,
    Up,
    Previous,
    Next,
    Terminus,
    Top,
}

impl Metro {
    /// A key went down on the metro map; returns whether it was taken.
    pub(crate) fn key_pressed(&mut self, vcx: &mut ViewMut<'_>, ks: &Keystroke) -> bool {
        let m = ks.modifiers;
        if m.alt {
            return false;
        }
        let command = m.control || m.platform;
        if Key::of(ks) == Some(Key::Tab) && !command {
            let board = !m.shift;
            if self.board.rect.is_none() || self.board.focus == board {
                return false; // on to the window's next pane
            }
            self.board.focus = board;
            vcx.core.viewport_mut().set_keyboard_focus(true);
            if let Some(item) = vcx.core.sel().cursor().filter(|_| board) {
                vcx.core.viewport_mut().scroll_mut().to_item = Some(item);
            }
            vcx.notify();
            return true;
        }
        if self.board.has_keys() {
            return false;
        }
        if Key::of(ks) == Some(Key::Escape) && !command && !m.shift {
            if self.stations.drop_picks() {
                vcx.notify();
                return true;
            }
            return false;
        }
        self.stations.sync(&self.plan, self.slot.get(), vcx.core);
        if Key::of(ks) == Some(Key::Space) && command {
            if let Some(s) = self.plan.station(self.picks.cursor()) {
                self.stations.select(&self.plan, &mut self.picks, vcx, s, SelectGesture::Toggle);
                vcx.core.viewport_mut().set_keyboard_focus(true);
                vcx.notify();
            }
            return true;
        }
        use Orientation::{Horizontal, Vertical};
        let step = match (Key::of(ks), self.plan.orientation()) {
            (Some(Key::ArrowDown), Vertical) | (Some(Key::ArrowRight), Horizontal) => Step::Deeper,
            (Some(Key::ArrowUp), Vertical) | (Some(Key::ArrowLeft), Horizontal) => Step::Up,
            (Some(Key::ArrowLeft), Vertical) | (Some(Key::ArrowUp), Horizontal) => Step::Previous,
            (Some(Key::ArrowRight), Vertical) | (Some(Key::ArrowDown), Horizontal) => Step::Next,
            (Some(Key::PageDown | Key::End), _) => Step::Terminus,
            (Some(Key::PageUp | Key::Home), _) => Step::Top,
            _ => return false,
        };
        if let Some(s) = step_from(&self.plan, self.plan.station(self.picks.cursor()), step) {
            self.key_go(vcx, s, m);
        }
        true
    }

    /// Moves the focus to station `s` from the keyboard: it alone is selected, Shift adds it, Ctrl only focuses it.
    pub(super) fn key_go(&mut self, vcx: &mut ViewMut<'_>, s: u32, m: Modifiers) {
        let node = self.plan.map().stations[s as usize].node;
        if node == NONE {
            return; // its folder is gone, the next paint builds the map without it
        }
        if m.control || m.platform {
            self.picks.set_cursor(Some(node));
        } else {
            let gesture = if m.shift { SelectGesture::Add } else { SelectGesture::Only };
            self.stations.select(&self.plan, &mut self.picks, vcx, s, gesture);
        }
        vcx.core.viewport_mut().set_keyboard_focus(true);
        let geo = self.geo();
        let (w, bounds) = (geo.place(s), geo.bounds());
        self.camera.reveal(self.counts.area(), bounds, w);
        vcx.notify();
    }

    /// Type-ahead on the map: the next station (after the focused one when `skip_current`) whose name starts with
    /// `prefix` (lowercase).
    pub(crate) fn type_ahead_to(&mut self, vcx: &mut ViewMut<'_>, prefix: &str, skip_current: bool) {
        let Some(tree) = self.slot.model().cloned() else { return };
        self.stations.sync(&self.plan, self.slot.get(), vcx.core);
        let map = self.plan.map();
        let n = map.stations.len() as u32;
        if n == 0 {
            return;
        }
        let start = self.plan.station(self.picks.cursor()).map_or(0, |s| s + skip_current as u32);
        let found = (0..n).map(|k| (start + k) % n).find(|&s| {
            let node = map.stations[s as usize].node;
            if node == NONE {
                false
            } else if node == 0 {
                top_name(&self.slot).to_lowercase().starts_with(prefix)
            } else {
                tree.lower(node).starts_with(prefix)
            }
        });
        if let Some(s) = found {
            self.key_go(vcx, s, Modifiers::none());
        }
    }
}

/// The station a key moves the focus to from station `cursor` (without a focused station on the map: "YOU", else
/// the top).
fn step_from(plan: &Plan, cursor: Option<u32>, step: Step) -> Option<u32> {
    let map = plan.map();
    if map.stations.is_empty() {
        return None;
    }
    let Some(cur) = cursor else { return Some(plan.here().unwrap_or(0)) };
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

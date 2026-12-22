//! Mouse and keys in the office. A click uses what it hits: the light switch, the window and the pinboard, which come
//! closer, a sheet to write on, a page of the calendar; beside them it leads back to the overview. A double click on
//! free paper or cork makes a task. Dragging takes a sheet or a pin along, elsewhere it looks around. The wheel walks
//! towards what the pointer is on and back, and the pointer resting at the picture's edge turns the viewer, as the
//! arrow keys do. Typing looks for sheets, 1 to 4 change the calendar's sheet, Page Up and Page Down its page, Home
//! leads to today. Close to the timer, which the winding key leads to, dragging and the arrow keys turn it. Esc ends what is going on, then it leads back to the overview.

use crate::OfficeView;
use crate::board::{BoardUse, Dropped, Pinned};
use crate::clockwork;
use crate::computer::{Power, Visit};
use crate::desk::Grip;
use crate::disk::disk;
use crate::keeper::keeper;
use crate::model::{CalendarSheet, Paging, ProjectId, Stepped, TimerLength};
use crate::paint::{aspect, gait, in_picture};
use crate::pointer::Motion;
use crate::prefs::{OfficePrefs, PREFS};
use crate::room::Thing;
use crate::viewer::{Stand, Turn};
use filemar_core::keys::{Key, KeyboardShortcut, Modifiers};
use filemar_ui_base::anim;
use filemar_ui_base::geom::{Rect, V2};
use filemar_ui_base::keys::Pressed as _;
use filemar_view::view_cx::ViewMut;
use filemar_view::view_mouse::{PressTo, RowsMove, ViewMouse};
use filemar_view::view_roles::{KeyUse, ViewKeys};
use gpui::space::Ray;
use gpui::{
    App, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ScrollDelta, ScrollEvent, Window,
};

/// Lines a wheel scrolls for one notch.
const LINES_PER_NOTCH: f32 = 3.0;
/// Pixels a touchpad scrolls for one notch of a wheel.
const PIXELS_PER_NOTCH: f32 = 60.0;

impl ViewMouse for OfficeView {
    /// The office shows no items, so an open rename has nothing to stay for.
    fn press_to(&mut self, _: &mut ViewMut<'_>, _: &MouseDownEvent, _: &mut App) -> PressTo {
        PressTo::View
    }

    fn captures(&self, button: MouseButton) -> bool {
        button == MouseButton::Left
    }

    fn mouse_down(&mut self, vcx: &mut ViewMut<'_>, e: &MouseDownEvent, window: &mut Window, cx: &mut App) {
        if self.editor.is_some() {
            // Beside the sheet: it is put back, and that is all this press does.
            return self.close_editor(vcx, window, cx);
        }
        window.focus(vcx.core.focus(), cx);
        if e.button == MouseButton::Left {
            self.pointer.press(V2::from_point(e.position), self.viewer.look());
        }
    }

    fn mouse_move(&mut self, vcx: &mut ViewMut<'_>, e: &MouseMoveEvent, over: bool, cx: &mut App) -> Option<RowsMove> {
        if self.editor.is_some() {
            // The head keeps still while the user writes.
            self.pointer.left();
            return None;
        }
        if e.pressed_button != Some(MouseButton::Left) {
            // The release was lost, outside the window for example.
            self.pointer.release();
            self.grip = None;
            if self.board.is_carrying() {
                self.board.cancel();
            }
        }
        let area = vcx.core.viewport().body();
        if !over && !self.pointer.drags() {
            self.pointer.left();
            return None;
        }
        let (at, now) = (V2::from_point(e.position), anim::now());
        match self.pointer.moved(at, area, now) {
            Motion::Over => self.viewer.turn_head(in_picture(at, area)),
            Motion::DragBegins(from) => {
                if let Some(sight) = self.sight(from, area) {
                    match self.room.thing_at(sight) {
                        Some(Thing::Pinned(pinned)) => _ = self.board.grab(&pinned, sight),
                        Some(Thing::Timer) if self.viewer.stand() == Stand::Timer => self.grip = Grip::at(sight, cx),
                        Some(_) | None => {}
                    }
                }
                self.carry(at, area);
            }
            Motion::Drags(_) if self.grip.is_some() => self.turn_timer(at, area, cx),
            Motion::Drags(_) if self.board.is_carrying() => self.carry(at, area),
            Motion::Drags(look) => self.viewer.look_to(look),
        }
        if let Some(wait) = self.pointer.turns_in(now) {
            vcx.repaint_after(wait);
        }
        vcx.notify();
        None
    }

    fn mouse_up(&mut self, vcx: &mut ViewMut<'_>, e: &MouseUpEvent, cx: &mut App) -> bool {
        if e.button == MouseButton::Left {
            let area = vcx.core.viewport().body();
            let click = self.pointer.release();
            if self.grip.take().is_some() {
                // The timer stays as it was turned.
            } else if self.board.is_carrying() {
                let at = V2::from_point(e.position);
                self.carry(at, area);
                self.let_go(vcx, at, area, cx);
            } else if let Some(sight) = click.and_then(|at| self.sight(at, area)) {
                self.click(vcx, sight, Clicks::of(e.click_count), cx);
            }
            vcx.notify();
        }
        false
    }

    fn wheel(&mut self, vcx: &mut ViewMut<'_>, e: &ScrollEvent, _: &mut App) -> bool {
        let notches = match e.delta {
            ScrollDelta::Lines(d) => d.y / LINES_PER_NOTCH,
            ScrollDelta::Pixels(d) => f32::from(d.y) / PIXELS_PER_NOTCH,
        };
        let area = vcx.core.viewport().body();
        if let Some(sight) = self.sight(V2::from_point(e.position), area) {
            self.viewer.walk(sight.direction, notches, aspect(area), gait(self.motion));
            vcx.notify();
        }
        false
    }
}

impl ViewKeys for OfficeView {
    /// The list's own keys stay off: its rows are not to be seen here.
    fn key_down(&mut self, vcx: &mut ViewMut<'_>, e: &KeyDownEvent, window: &mut Window, cx: &mut App) -> KeyUse {
        if self.editor.is_some() {
            // While a field of the sheet has the focus, the keys are its own.
            if vcx.core.focus().is_focused(window) && Key::of(&e.keystroke) == Some(Key::Escape) {
                self.close_editor(vcx, window, cx);
                return KeyUse::Used;
            }
            return KeyUse::Unused;
        }
        if self.computer.has_keys(window, cx) {
            return KeyUse::Unused;
        }
        let used = match KeyboardShortcut::of(&e.keystroke) {
            Some(shortcut) if shortcut.modifiers.ctrl || shortcut.modifiers.alt => history_key(shortcut, window, cx),
            _ if self.viewer.stand() == Stand::Timer && timer_key(e, cx) => true,
            _ => self.typed(e, cx) || self.plain_key(vcx, e, cx),
        };
        if used {
            vcx.notify();
            KeyUse::Used
        } else {
            KeyUse::Unused
        }
    }
}

/// Ctrl+Z takes back what was done to the office, Ctrl+Y and Ctrl+Shift+Z do it again. The keys are the office's also
/// when there is nothing to take back: the file operations they belong to elsewhere are not to be seen here.
pub(crate) fn history_key(shortcut: KeyboardShortcut, window: &mut Window, cx: &mut App) -> bool {
    let Modifiers { ctrl: true, alt: false, shift } = shortcut.modifiers else { return false };
    let stepped = match (shortcut.key, shift) {
        (Key::Z, false) => keeper(cx).undo(cx),
        (Key::Z, true) | (Key::Y, false) => keeper(cx).redo(cx),
        _ => return false,
    };
    match stepped {
        Some(Stepped::Renaming(renaming)) => disk(cx).rename(renaming, window, cx),
        Some(Stepped::Office) | None => {}
    }
    true
}

/// Close to the timer the arrow keys turn it, and Enter and the space bar press it.
fn timer_key(e: &KeyDownEvent, cx: &mut App) -> bool {
    const FEW: i8 = 1;
    const MANY: i8 = 5;
    let turn = |minutes: i8, cx: &mut App| {
        const MINUTE: f32 = 60.0;
        let shown = clockwork::timer(cx).left(std::time::Instant::now()).as_secs_f32() / MINUTE;
        clockwork::turn_timer(TimerLength::nearest(shown).plus(minutes), cx);
    };
    match Key::of(&e.keystroke) {
        Some(Key::ArrowRight) => turn(FEW, cx),
        Some(Key::ArrowLeft) => turn(-FEW, cx),
        Some(Key::ArrowUp) => turn(MANY, cx),
        Some(Key::ArrowDown) => turn(-MANY, cx),
        Some(Key::Enter | Key::Space) => clockwork::press_timer(cx),
        _ => return false,
    }
    true
}

/// How often the button was pressed at one place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Clicks {
    One,
    Two,
}

impl Clicks {
    fn of(count: usize) -> Clicks {
        if count == 2 { Clicks::Two } else { Clicks::One }
    }
}

/// What a click does.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Use {
    Lamp,
    /// Goes to the computer, switched on.
    Computer,
    /// Switches the computer on or off.
    Tower,
    /// Starts the timer or interrupts it.
    Timer,
    /// Answers what the radio calls for.
    Radio,
    /// Takes a sip of water.
    Drink,
    Go(Stand),
    Board(BoardUse),
}

impl OfficeView {
    fn at_overview(&self) -> bool {
        self.viewer.stand() == Stand::Overview && self.viewer.is_settled()
    }

    /// What a click along `sight` does from where the viewer is; `None`: nothing is there to be used.
    pub(crate) fn use_along(&self, sight: Ray, cx: &App) -> Option<Use> {
        let closer = || {
            let is_there = self.viewer.stand() == Stand::Pinboard && self.viewer.is_settled();
            (!is_there).then_some(Use::Go(Stand::Pinboard))
        };
        match self.room.thing_at(sight)? {
            Thing::LightSwitch => Some(Use::Lamp),
            Thing::Computer => {
                let is_there = self.viewer.stand() == Stand::Computer && self.computer.power() == Power::On;
                (!is_there).then_some(Use::Computer)
            }
            Thing::Tower => Some(Use::Tower),
            Thing::Timer => Some(Use::Timer),
            Thing::WindingKey if self.viewer.stand() == Stand::Timer => Some(Use::Go(Stand::Overview)),
            Thing::WindingKey => Some(Use::Go(Stand::Timer)),
            // Close to it, what is on the card is used itself.
            Thing::TimerCard => (self.viewer.stand() != Stand::Timer).then_some(Use::Go(Stand::Timer)),
            Thing::Water => Some(Use::Drink),
            Thing::Radio => clockwork::announcement(cx).map(|_| Use::Radio),
            Thing::Window if self.viewer.stand() == Stand::Window => Some(Use::Go(Stand::Overview)),
            Thing::Window => Some(Use::Go(Stand::Window)),
            Thing::Pinboard => {
                self.board.use_at(&Pinned::Calendar, sight).filter(BoardUse::is_pin).map(Use::Board).or_else(closer)
            }
            Thing::Pinned(pinned) => self.board.use_at(&pinned, sight).map(Use::Board).or_else(closer),
        }
    }

    /// The project that what `sight` meets belongs to: a name plate, its board, or the computer that shows its files.
    pub(crate) fn project_along(&self, sight: Ray, cx: &App) -> Option<ProjectId> {
        match self.room.thing_at(sight)? {
            Thing::Computer => self.computer.shown_project(cx),
            Thing::Pinboard | Thing::Pinned(_) => self.board.project_along(sight),
            Thing::LightSwitch | Thing::Window | Thing::Tower => None,
            Thing::Timer | Thing::WindingKey | Thing::TimerCard | Thing::Radio | Thing::Water => None,
        }
    }

    fn click(&mut self, vcx: &mut ViewMut<'_>, sight: Ray, clicks: Clicks, cx: &mut App) {
        if clicks == Clicks::Two
            // The first click may have moved the viewer on: the place it hit counts.
            && let Some(place) = self.free_click.take()
        {
            self.to_open = self.board.new_task(place, None, cx);
            return;
        }
        let found = self.use_along(sight, cx);
        let is_free = !matches!(found, Some(Use::Board(_)));
        self.free_click = if is_free { self.board.free_place(sight) } else { None };
        match found {
            Some(Use::Lamp) => self.room.switch_lamp(),
            Some(Use::Computer) => self.to_visit = Some(Visit::Look),
            Some(Use::Tower) => match self.computer.power() {
                Power::On => self.computer.switch_off(),
                Power::Off => self.to_visit = Some(Visit::Look),
            },
            Some(Use::Timer) => clockwork::press_timer(cx),
            Some(Use::Radio) => clockwork::silence(cx),
            Some(Use::Drink) => clockwork::drink(cx),
            Some(Use::Go(stand)) => self.viewer.go(stand),
            Some(Use::Board(board_use)) => self.use_board(vcx, board_use, cx),
            // A click beside everything leads back, one on the free paper right before the eyes does not.
            None if self.free_click.is_none() && self.room.thing_at(sight).is_none() => self.viewer.go(Stand::Overview),
            None => {}
        }
    }

    fn use_board(&mut self, vcx: &mut ViewMut<'_>, board_use: BoardUse, cx: &mut App) {
        match board_use {
            BoardUse::Show(page) => self.board.show(page),
            BoardUse::Turn(paging) => self.board.turn(paging),
            BoardUse::SwitchFreeDays => change_prefs(vcx, cx, |prefs| prefs.free_days = prefs.free_days.switched()),
            BoardUse::SwitchDayOff(day) => change_prefs(vcx, cx, |prefs| prefs.hours.switch_day_off(day)),
            BoardUse::Open(to_open) => self.to_open = Some(to_open),
            BoardUse::ShowProject(project) => self.board.show_project(project),
            BoardUse::ShowFiles(project, None) => self.to_visit = Some(Visit::Project(project)),
            BoardUse::ShowFiles(project, Some(file)) => self.to_visit = Some(Visit::File(project, file)),
            BoardUse::NewProject => self.to_open = Some(self.board.new_project(cx)),
            BoardUse::LookFor(tag) => self.board.search_mut().switch_pin(tag),
        }
    }

    /// The hand moves to what is seen at the window point `at`.
    fn carry(&mut self, at: V2, area: Rect) {
        if let Some(sight) = self.sight(at, area) {
            self.board.carry(sight);
        }
    }

    /// The hand that turns the timer moves to the window point `at`.
    fn turn_timer(&mut self, at: V2, area: Rect, cx: &mut App) {
        let turned = self.grip.zip(self.sight(at, area)).and_then(|(grip, sight)| grip.turned(sight));
        if let Some(length) = turned {
            clockwork::turn_timer(length, cx);
        }
    }

    /// Lets go of what is carried at the window point `at`. The timer starts for the project of a task or name plate
    /// that is let go over it, which goes back to where it was.
    fn let_go(&mut self, vcx: &mut ViewMut<'_>, at: V2, area: Rect, cx: &mut App) {
        let over_timer = self.sight(at, area).and_then(|sight| self.room.thing_at(sight)) == Some(Thing::Timer);
        if over_timer && let Some(project) = self.board.carried_project(keeper(cx).office(cx)) {
            self.board.cancel();
            clockwork::start_for(project, cx);
            return;
        }
        match self.board.let_go(vcx.host().path_case(), cx) {
            Some(Dropped::Open(to_open)) => self.to_open = Some(to_open),
            Some(Dropped::WorkLine(moved)) => change_prefs(vcx, cx, |prefs| moved.apply(&mut prefs.hours)),
            Some(Dropped::Done) | None => {}
        }
    }

    /// Typing looks for sheets; returns whether the key was for that.
    fn typed(&mut self, e: &KeyDownEvent, _: &mut App) -> bool {
        let search = self.board.search_mut();
        if Key::of(&e.keystroke) == Some(Key::Backspace) {
            return search.erase();
        }
        // Without a search the digits change the calendar's sheet.
        if search.text().is_empty() && Key::of(&e.keystroke).and_then(Key::digit).is_some() {
            return false;
        }
        let typed = e.keystroke.key_char.as_deref().filter(|text| !text.contains(char::is_control));
        typed.is_some_and(|text| search.type_text(text))
    }

    /// A key without Ctrl or Alt; returns whether it does something.
    fn plain_key(&mut self, vcx: &mut ViewMut<'_>, e: &KeyDownEvent, cx: &mut App) -> bool {
        let Some(key) = Key::of(&e.keystroke) else { return false };
        if let Some(sheet) = key.digit().and_then(|digit| CalendarSheet::ALL.get(usize::from(digit).checked_sub(1)?)) {
            self.board.show_sheet(*sheet);
            return true;
        }
        let turn = match key {
            Key::ArrowLeft => Turn::Left,
            Key::ArrowRight => Turn::Right,
            Key::ArrowUp => Turn::Up,
            Key::ArrowDown => Turn::Down,
            Key::PageUp => {
                self.board.turn(Paging::Back);
                return true;
            }
            Key::PageDown => {
                self.board.turn(Paging::On);
                return true;
            }
            Key::Home => {
                self.board.show_today();
                return true;
            }
            Key::Enter => {
                let Some(found) = self.board.first_found(cx) else { return false };
                self.use_board(vcx, found, cx);
                return true;
            }
            Key::Escape => {
                if self.board.cancel() {
                    return true;
                }
                if self.at_overview() {
                    return false;
                }
                self.viewer.go(Stand::Overview);
                return true;
            }
            _ => return false,
        };
        self.viewer.turn(turn);
        true
    }
}

fn change_prefs(vcx: &mut ViewMut<'_>, cx: &mut App, mut f: impl FnMut(&mut OfficePrefs)) {
    vcx.host().change_views(cx, &mut |sections| PREFS.change(sections, &mut f));
}

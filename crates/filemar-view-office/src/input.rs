//! Mouse and keys in the office. A click uses what it hits: the light switch, a day or a project on the calendar, a
//! sheet to write on; calendar, pinboard and window come closer, and a click beside them leads back to the overview. A
//! double click brings a thing close. Before the pinboard a click on free cork makes a task, elsewhere a double click there. Dragging takes a sheet, a project or a pin
//! along, elsewhere it looks around. The wheel walks towards what the pointer is on and back, and the pointer resting at
//! the picture's edge turns the viewer, as the arrow keys do. Typing looks for projects and sheets, Page Up and Page
//! Down turn the calendar's months, Home leads to today. Dragging the timer turns it. Close to it, where the winding key
//! leads, the arrow keys do so too, 1 to 3 choose what it measures and Page Up and Page Down the current project. Sheets are
//! dragged into the waste basket. A click on the picture of the seasons chooses the one outside. A picture frame comes close, and an empty one or a second click leads to where its picture is chosen. The tape measure begins and ends placing the things themselves. Tab goes through the
//! sheets and things, Enter uses the chosen one, Shift+Enter brings it close, Shift with an arrow key moves it, Delete
//! throws it away, and Insert makes a task. A click on the desk leads to the papers on it: one takes a paper into the hand
//! and puts it back, a double click opens it, and dragging moves it. Esc ends what is going on, then it leads back to the overview.

use crate::OfficeView;
use crate::board::{Dropped, Found, HandPlace, Pinned, ToOpen};
use crate::clockwork;
use crate::computer::{Power, Visit};
use crate::current::{current, start_project, take_up};
use crate::desk::{Grip, PlantPart, seen_place, take_up_neighbor};
use crate::disk::disk;
use crate::documents::{AboutLink, DocumentUse};
use crate::focus::Stop;
use crate::keeper::keeper;
use crate::model::{
    Base, Board, ChangeId, DeskPaper, DeskSpot, Furnishing, Paging, ProjectId, SeasonChoice, Stepped, Stretch,
    TimerLength,
};
use crate::paint::{aspect, gait, in_picture};
use crate::placing::put_back;
use crate::pointer::Motion;
use crate::prefs::{OfficePrefs, PREFS};
use crate::room::Thing;
use crate::viewer::{Stand, Turn};
use crate::wall_calendar::CalendarUse;
use crate::wording::unnamed_project;
use filemar_audio::sound::Sound;
use filemar_core::keys::{Key, KeyboardShortcut, Modifiers};
use filemar_ui_base::anim;
use filemar_ui_base::geom::{Rect, V2};
use filemar_ui_base::keys::Pressed as _;
use filemar_view::view_cx::ViewMut;
use filemar_view::view_host::ViewHost;
use filemar_view::view_mouse::{PressTo, RowsMove, ViewMouse};
use filemar_view::view_roles::{KeyUse, ViewKeys};
use gpui::space::Ray;
use gpui::space::glam::Vec2;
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
        if self.made_task && Clicks::of(e.click_count) == Clicks::Two {
            return;
        }
        if self.editor.is_some() {
            // Beside the sheet: it is put back, and that is all this press does, unless it is the second one on the stack
            // of sticky notes, whose first took the sheet.
            self.close_editor(vcx, window, cx);
            if Clicks::of(e.click_count) == Clicks::Two
                && let Some(stand) = self.clicked.take().and_then(|thing| thing.close_stand())
            {
                self.viewer.go(stand);
            }
            return;
        }
        window.focus(vcx.core.focus(), cx);
        self.chosen = None;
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
            self.desk.cancel();
            self.documents.cancel();
            if self.board.is_carrying() {
                self.board.cancel();
                self.come_back();
            }
        }
        let area = vcx.core.viewport().body();
        if !over && !self.pointer.drags() {
            self.pointer.left();
            self.computer.pointer_moved(false);
            return None;
        }
        let (at, now) = (V2::from_point(e.position), anim::now());
        let before = self.pointer.at();
        match self.pointer.moved(at, area, now) {
            Motion::Over => {
                self.viewer.turn_head(in_picture(at, area));
                if !self.is_placing() {
                    let thing = self.sight(at, area).and_then(|sight| self.room.thing_at(sight));
                    self.computer.pointer_moved(thing == Some(Thing::Standing(Furnishing::Monitor)));
                    self.stroke_leaf(before, at, area, cx);
                }
            }
            Motion::DragBegins(from) => {
                self.unrest.stir(now);
                let sight = self.sight(from, area);
                if self.is_placing() {
                    if let Some((sight, thing)) = sight.and_then(|sight| Some((sight, self.furnishing_at(sight)?))) {
                        self.turning = None;
                        self.desk.grab(thing, sight);
                    }
                } else if let Some(sight) = sight {
                    match self.room.thing_at(sight) {
                        Some(Thing::Pinned(pinned)) => self.board.grab(&pinned, sight, cx),
                        Some(Thing::Standing(Furnishing::WallCalendar)) => {
                            if let Some(project) = self.calendar.use_along(sight).and_then(CalendarUse::project) {
                                self.board.grab_project_card(project, sight, cx);
                            }
                        }
                        Some(Thing::Standing(Furnishing::StickyPad)) => {
                            self.board.grab(&Pinned::StickyPad, sight, cx);
                        }
                        Some(Thing::Document(paper)) if self.viewer.stand() == Stand::Desk => {
                            self.documents.grab(&paper, sight);
                        }
                        Some(Thing::Standing(Furnishing::Timer)) => {
                            self.grip = Grip::at(sight, self.desk.placement(Furnishing::Timer), cx);
                        }
                        Some(_) | None => {}
                    }
                }
                self.carry(at, area);
            }
            Motion::Drags(look) => {
                self.unrest.stir(now);
                if self.grip.is_some() {
                    self.turn_timer(at, area, cx);
                } else if self.board.is_carrying() || self.desk.is_moving() || self.documents.is_dragged() {
                    self.carry(at, area);
                } else {
                    self.viewer.look_to(look);
                }
            }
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
            } else if self.put_down(vcx, cx) {
                // It stands where there is room for it.
            } else if self.documents.drop(vcx.host().path_case(), cx) {
                clockwork::play(Sound::Paper, cx);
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

    fn wheel(&mut self, vcx: &mut ViewMut<'_>, e: &ScrollEvent, cx: &mut App) -> bool {
        let notches = match e.delta {
            ScrollDelta::Lines(d) => d.y / LINES_PER_NOTCH,
            ScrollDelta::Pixels(d) => f32::from(d.y) / PIXELS_PER_NOTCH,
        };
        let area = vcx.core.viewport().body();
        if let Some(sight) = self.sight(V2::from_point(e.position), area) {
            if self.is_placing() && self.turn_by_wheel(vcx, sight, notches, cx) {
                vcx.notify();
                return false;
            }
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
            Some(shortcut) if shortcut.modifiers.ctrl || shortcut.modifiers.alt => {
                history_key(vcx.host(), shortcut, window, cx)
            }
            shortcut if self.is_placing() => shortcut.is_some_and(|shortcut| self.placing_key(vcx, shortcut, cx)),
            Some(shortcut) if self.chosen_key(vcx, shortcut, cx) => true,
            _ if self.viewer.stand() == Stand::Near(Furnishing::Timer) && timer_key(e, cx) => true,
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
pub(crate) fn history_key(
    host: &'static dyn ViewHost,
    shortcut: KeyboardShortcut,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let Modifiers { ctrl: true, alt: false, shift } = shortcut.modifiers else { return false };
    let stepped = match (shortcut.key, shift) {
        (Key::Z, false) => keeper(cx).undo(cx),
        (Key::Z, true) | (Key::Y, false) => keeper(cx).redo(cx),
        _ => return false,
    };
    match stepped {
        Some(Stepped::Renaming(renaming)) => disk(cx).rename(renaming, window, cx),
        Some(Stepped::Moved(thing, place)) => put_back(host, thing, place, cx),
        Some(Stepped::Office) | None => {}
    }
    true
}

/// Close to the timer the arrow keys turn it, Enter and the space bar press it, the digits choose what it measures, and
/// Page Up and Page Down the current project.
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
        Some(Key::PageUp) => take_up_neighbor(Paging::Back, cx),
        Some(Key::PageDown) => take_up_neighbor(Paging::On, cx),
        Some(key) => {
            let stretch = key.digit().and_then(|digit| Stretch::ALL.get(usize::from(digit).checked_sub(1)?));
            let Some(stretch) = stretch else { return false };
            clockwork::choose(*stretch, cx);
        }
        None => return false,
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
    CeilingLamp,
    DeskLamp,
    /// Goes to the computer, switched on.
    Computer,
    /// Goes to the computer to choose the pictures in the frames.
    ChoosePictures,
    /// Switches the computer on or off.
    Tower,
    /// Starts the timer or interrupts it.
    Timer,
    /// Presses a key of the radio, which answers what it calls for.
    Radio,
    /// Begins placing the things.
    PlaceThings,
    /// Takes a sip of water.
    Drink,
    /// Takes a sip of coffee, or pours a new one.
    SipCoffee,
    /// Lets another season be seen outside.
    Season(SeasonChoice),
    /// Leads the calendar back to today.
    Today,
    Stroke(PlantPart),
    /// Takes what was thrown away last out of the waste basket.
    FetchBack,
    Go(Stand),
    Calendar(CalendarUse),
    /// Takes a sheet from the board to write on it.
    Write(ToOpen),
    /// Hangs up a new task to write on it.
    NewTask,
    Document(DocumentUse),
}

impl Use {
    /// What is heard with it, unless what is used takes care of that itself.
    fn sound(&self) -> Option<Sound> {
        match self {
            Use::CeilingLamp => Some(Sound::Switch),
            Use::DeskLamp => Some(Sound::LampSwitch),
            Use::Radio => Some(Sound::Key),
            Use::Season(_) => Some(Sound::Click),
            Use::Today | Use::FetchBack | Use::Write(_) | Use::NewTask | Use::Document(_) => Some(Sound::Paper),
            Use::Calendar(calendar_use) => Some(calendar_use.sound()),
            // Coming to the computer only wakes its screen.
            Use::Computer | Use::ChoosePictures | Use::Go(_) => None,
            // It depends on how they are, or they are used in other ways too.
            Use::Tower | Use::Timer | Use::PlaceThings => None,
            Use::Drink | Use::SipCoffee | Use::Stroke(_) => None,
        }
    }
}

impl OfficeView {
    fn at_overview(&self) -> bool {
        self.viewer.stand() == Stand::Overview && self.viewer.is_settled()
    }

    /// Goes to the pinboard, unless the user is there.
    fn closer(&self) -> Option<Use> {
        let is_there = match self.viewer.stand() {
            Stand::Pinboard | Stand::Reading => self.viewer.is_settled(),
            _ => false,
        };
        (!is_there).then_some(Use::Go(Stand::Pinboard))
    }

    /// Goes close to `furnishing`, unless the user is there.
    fn approach(&self, furnishing: Furnishing) -> Option<Use> {
        let near = Stand::Near(furnishing);
        (self.viewer.stand() != near || !self.viewer.is_settled()).then_some(Use::Go(near))
    }

    /// What a click along `sight` does from where the viewer is; `None`: nothing is there to be used.
    pub(crate) fn use_along(&self, sight: Ray, cx: &App) -> Option<Use> {
        let thing = self.room.thing_at(sight);
        if self.viewer.stand() == Stand::Desk
            && let Some(document_use) = self.documents.use_along(sight, thing.as_ref())
        {
            return Some(Use::Document(document_use));
        }
        match thing? {
            Thing::Standing(Furnishing::WallCalendar) => {
                let found = self.calendar.use_along(sight).map(Use::Calendar);
                found.or_else(|| self.approach(Furnishing::WallCalendar))
            }
            Thing::Standing(Furnishing::SeasonsPicture) => {
                let chosen = self.seasons.choice_along(sight, self.desk.placement(Furnishing::SeasonsPicture));
                chosen.map(Use::Season).or_else(|| self.approach(Furnishing::SeasonsPicture))
            }
            Thing::Pinned(pinned) => self.use_of_pinned(&pinned, cx).or_else(|| self.closer()),
            Thing::Standing(Furnishing::Pinboard) => {
                self.closer().or_else(|| self.board.is_free(sight).then_some(Use::NewTask))
            }
            thing => self.use_of(&thing, cx),
        }
    }

    /// What using something on the board does: a sheet is written on, and the number of files leads to the desk.
    fn use_of_pinned(&self, pinned: &Pinned, cx: &App) -> Option<Use> {
        match pinned {
            Pinned::FileTag => Some(Use::Go(Stand::Desk)),
            pinned => self.board.to_open(pinned, cx).map(Use::Write),
        }
    }

    /// What using `thing` does, wherever it is touched.
    fn use_of(&self, thing: &Thing, cx: &App) -> Option<Use> {
        match thing {
            Thing::LightSwitch => Some(Use::CeilingLamp),
            Thing::Window if self.viewer.stand() == Stand::Window => Some(Use::Go(Stand::Overview)),
            Thing::Window => Some(Use::Go(Stand::Window)),
            Thing::Standing(furnishing) => self.use_of_furnishing(*furnishing, cx),
            Thing::WindingKey if self.viewer.stand() == Stand::Near(Furnishing::Timer) => {
                Some(Use::Go(Stand::Overview))
            }
            Thing::WindingKey => Some(Use::Go(Stand::Near(Furnishing::Timer))),
            // Close to it, what is on the card is used itself.
            Thing::TimerCard => (self.viewer.stand() != Stand::Near(Furnishing::Timer))
                .then_some(Use::Go(Stand::Near(Furnishing::Timer))),
            Thing::Leaf(leaf) => Some(Use::Stroke(PlantPart::Leaf(*leaf))),
            Thing::Pinned(_) => self.closer(),
            Thing::Document(_) => Some(Use::Go(Stand::Desk)),
            Thing::Table if self.viewer.stand() == Stand::Overview => Some(Use::Go(Stand::Desk)),
            Thing::Table => Some(Use::Go(Stand::Overview)),
        }
    }

    fn use_of_furnishing(&self, furnishing: Furnishing, cx: &App) -> Option<Use> {
        match furnishing {
            Furnishing::DeskLamp => Some(Use::DeskLamp),
            Furnishing::TapeMeasure => Some(Use::PlaceThings),
            Furnishing::Water => Some(Use::Drink),
            Furnishing::Cup => Some(Use::SipCoffee),
            Furnishing::Glasses => Some(Use::Go(Stand::Reading)),
            Furnishing::TearCalendar => Some(Use::Today),
            Furnishing::Plant => Some(Use::Stroke(PlantPart::Pot)),
            Furnishing::StickyPad => self.board.to_open(&Pinned::StickyPad, cx).map(Use::Write),
            Furnishing::Basket => {
                let keeper = keeper(cx);
                let lying = keeper.basket(cx).lying(keeper.office(cx)).next();
                lying.map(|_| Use::FetchBack).or_else(|| self.approach(furnishing))
            }
            Furnishing::Monitor | Furnishing::Keyboard | Furnishing::Mouse => {
                let is_there = self.viewer.stand().is_at_computer() && self.computer.power() == Power::On;
                (!is_there).then_some(Use::Computer)
            }
            Furnishing::FirstFrame | Furnishing::SecondFrame | Furnishing::ThirdFrame => {
                let frames = &keeper(cx).office(cx).frames;
                let has_picture = furnishing.frame().is_some_and(|frame| frames.picture(frame).is_some());
                has_picture.then(|| self.approach(furnishing)).flatten().or(Some(Use::ChoosePictures))
            }
            Furnishing::Tower => Some(Use::Tower),
            Furnishing::Timer => Some(Use::Timer),
            Furnishing::Radio => {
                let calls = clockwork::announcement(cx).map(|_| Use::Radio);
                calls.or_else(|| self.approach(furnishing)).or(Some(Use::Radio))
            }
            Furnishing::WallCalendar | Furnishing::WallClock => self.approach(furnishing),
            // Without a place on it, one after the other is chosen.
            Furnishing::SeasonsPicture => Some(Use::Season(clockwork::prefs(cx).season.next())),
            Furnishing::Pinboard => self.closer(),
        }
    }

    /// The project that what `sight` meets belongs to: its row on the calendar, its board, the desk with its papers, or
    /// the computer that shows its files.
    pub(crate) fn project_along(&self, sight: Ray, cx: &App) -> Option<ProjectId> {
        match self.room.thing_at(sight)? {
            Thing::Standing(Furnishing::Monitor | Furnishing::Keyboard | Furnishing::Mouse) => {
                self.computer.shown_project(cx)
            }
            Thing::Standing(Furnishing::Pinboard) | Thing::Pinned(_) => current(cx).project(),
            Thing::Document(_) | Thing::Table => current(cx).project(),
            Thing::Standing(Furnishing::WallCalendar) => self.calendar.use_along(sight)?.project(),
            Thing::Standing(_) | Thing::LightSwitch | Thing::Window => None,
            Thing::WindingKey | Thing::TimerCard | Thing::Leaf(_) => None,
        }
    }

    /// Where a paper comes to lie that is let go along `sight`, if that meets the desk or what lies on it.
    pub(crate) fn desk_spot_along(&self, sight: Ray) -> Option<DeskSpot> {
        match self.room.thing_at(sight)? {
            Thing::Table | Thing::Document(_) => {
                let at = seen_place(Base::Table, sight)?;
                DeskSpot::on_desk(at.x, at.y)
            }
            Thing::LightSwitch | Thing::Window | Thing::Standing(_) | Thing::Pinned(_) => None,
            Thing::WindingKey | Thing::TimerCard | Thing::Leaf(_) => None,
        }
    }

    fn click(&mut self, vcx: &mut ViewMut<'_>, sight: Ray, clicks: Clicks, cx: &mut App) {
        if clicks == Clicks::Two
            // The first click may have moved the viewer on: the place it hit counts.
            && std::mem::take(&mut self.free_click)
        {
            self.to_open = self.board.new_task(None, cx);
            clockwork::play(Sound::Paper, cx);
            return;
        }
        if clicks == Clicks::Two
            && let Some(Thing::Document(paper)) = &self.clicked
        {
            let paper = paper.clone();
            self.clicked = None;
            return self.open_document(paper, cx);
        }
        if clicks == Clicks::Two
            && let Some(clicked) = self.clicked.take()
            && let Some(stand) = clicked.close_stand()
        {
            if clicked == Thing::Standing(Furnishing::TapeMeasure) {
                // The user only wants to see it: the first click is taken back.
                self.switch_placing(cx);
            }
            return self.viewer.go(stand);
        }
        self.made_task = false;
        self.clicked = self.room.thing_at(sight);
        if self.is_placing() {
            self.free_click = false;
            return self.click_placing(sight, cx);
        }
        let found = self.use_along(sight, cx);
        let is_free = !matches!(found, Some(Use::Write(_) | Use::NewTask));
        self.free_click = is_free && self.board.is_free(sight);
        self.made_task = found == Some(Use::NewTask);
        match found {
            Some(found) => self.perform(vcx, found, cx),
            // A click beside everything leads back, one on the free paper right before the eyes does not.
            None if !self.free_click && self.room.thing_at(sight).is_none() => self.viewer.go(Stand::Overview),
            None => {}
        }
    }

    fn perform(&mut self, vcx: &mut ViewMut<'_>, what: Use, cx: &mut App) {
        if let Some(sound) = what.sound() {
            clockwork::play(sound, cx);
        }
        match what {
            Use::CeilingLamp => self.room.switch_ceiling_lamp(),
            Use::DeskLamp => self.room.switch_desk_lamp(),
            Use::Computer => self.to_visit = Some(Visit::Look),
            Use::ChoosePictures => self.to_visit = Some(Visit::Frames),
            Use::Tower => match self.computer.power() {
                Power::On => self.switch_computer_off(cx),
                Power::Off => {
                    clockwork::play(Sound::ComputerOn, cx);
                    self.to_visit = Some(Visit::Look);
                }
            },
            Use::Timer => clockwork::press_timer(cx),
            Use::Radio => clockwork::silence(cx),
            Use::PlaceThings => self.switch_placing(cx),
            Use::Drink => clockwork::drink(cx),
            Use::SipCoffee => clockwork::sip_coffee(cx),
            Use::Season(season) => change_prefs(vcx, cx, |prefs| prefs.season = season),
            Use::Today => self.calendar.show_today(),
            Use::Stroke(part) => {
                /// As far (pixels) as a hand strokes with a click.
                const STROKE: Vec2 = Vec2::new(-10.0, 22.0);
                self.stroke(part, STROKE, cx);
            }
            Use::FetchBack => keeper(cx).fetch_back(cx),
            Use::Go(stand) => self.viewer.go(stand),
            Use::Calendar(calendar_use) => self.use_calendar(vcx, calendar_use, cx),
            Use::Write(sheet) => self.to_open = Some(sheet),
            Use::NewTask => self.to_open = self.board.new_task(None, cx),
            Use::Document(document_use) => self.use_document(document_use, cx),
        }
    }

    fn use_document(&mut self, document_use: DocumentUse, cx: &App) {
        match document_use {
            DocumentUse::Take(paper) => self.documents.take(paper),
            DocumentUse::PutBack => _ = self.documents.put_back(),
            DocumentUse::Follow(link) => {
                self.documents.put_back();
                self.to_open = current(cx).project().map(|project| match link {
                    AboutLink::Edit => ToOpen::Project(project, ChangeId::new()),
                    AboutLink::Times => ToOpen::Times(project),
                });
            }
        }
    }

    /// Opens what lies on the desk: the description to write on it, files on the computer.
    fn open_document(&mut self, paper: DeskPaper, cx: &App) {
        self.documents.put_back();
        match paper {
            DeskPaper::About => {
                self.to_open = current(cx).project().map(|project| ToOpen::Project(project, ChangeId::new()));
            }
            DeskPaper::File(path) => self.to_visit = Some(Visit::File(path)),
            DeskPaper::Pile(_) => self.to_visit = Some(Visit::Files),
        }
    }

    fn use_calendar(&mut self, vcx: &mut ViewMut<'_>, calendar_use: CalendarUse, cx: &mut App) {
        match calendar_use {
            CalendarUse::Choose(period) => match self.calendar.choose(period, self.board.hours(), cx) {
                Some(board) => self.put_on_desk(board, cx),
                None => self.viewer.go(Stand::Near(Furnishing::WallCalendar)),
            },
            CalendarUse::PutOnDesk(board) => self.put_on_desk(board, cx),
            CalendarUse::NewProject => {
                let (project, change) = start_project(unnamed_project(), cx);
                self.to_open = Some(ToOpen::Project(project, change));
            }
            CalendarUse::SwitchDayOff(day) => change_prefs(vcx, cx, |prefs| prefs.hours.switch_day_off(day)),
            CalendarUse::ShowMore => self.calendar.show_more(),
        }
    }

    /// Puts what belongs to `board` on the desk and goes to where all of it is seen.
    fn put_on_desk(&mut self, board: Board, cx: &mut App) {
        self.switch_to(board, cx);
        self.viewer.go(Stand::Overview);
    }

    /// Takes up `board`; the computer shows its files then.
    pub(crate) fn switch_to(&mut self, board: Board, cx: &mut App) {
        take_up(board, cx);
        self.to_show = board.project().map(|_| Visit::Files);
    }

    fn turn_calendar(&mut self, paging: Paging, cx: &App) {
        self.calendar.turn(paging);
        clockwork::play(Sound::Paper, cx);
    }

    /// The hand moves to what is seen at the window point `at`. With a sheet at the picture's lower edge the user looks
    /// under the desk, where the waste basket is, and at the upper edge back.
    fn carry(&mut self, at: V2, area: Rect) {
        /// The parts of the picture's height that count as its edges.
        const LOWER: f32 = 0.93;
        const UPPER: f32 = 0.12;
        let height = (at.y - area.top()) / area.height();
        if self.board.carried_sheet().is_some() {
            if self.carried_from.is_none() && height > LOWER && self.viewer.stand() != Stand::UnderDesk {
                self.carried_from = Some(self.viewer.stand());
                self.viewer.go(Stand::UnderDesk);
            } else if height < UPPER {
                self.come_back();
            }
        }
        let place = self.hand_place();
        if let Some(sight) = self.sight(at, area) {
            self.board.carry(sight, place);
            self.desk.carry(sight);
            self.documents.drag(sight);
        }
    }

    /// Goes back to where the user was before they looked under the desk with a sheet.
    fn come_back(&mut self) {
        if let Some(stand) = self.carried_from.take() {
            self.viewer.go(stand);
        }
    }

    /// Strokes the leaf the pointer goes over from `before` to `at`.
    fn stroke_leaf(&mut self, before: Option<V2>, at: V2, area: Rect, cx: &App) {
        /// A pointer that hardly moves strokes nothing.
        const LEAST: f32 = 1.5;
        let Some(way) = before.map(|before| at - before).filter(|way| way.x.hypot(way.y) > LEAST) else { return };
        if let Some(Thing::Leaf(leaf)) = self.sight(at, area).and_then(|sight| self.room.thing_at(sight)) {
            self.stroke(PlantPart::Leaf(leaf), Vec2::new(way.x, way.y), cx);
        }
    }

    /// Strokes the plant with a movement of the hand of `pixels`.
    fn stroke(&mut self, part: PlantPart, pixels: Vec2, cx: &App) {
        if let Some(sound) = self.desk.stroke(part, pixels) {
            clockwork::play(sound, cx);
        }
    }

    /// The hand that turns the timer moves to the window point `at`.
    fn turn_timer(&mut self, at: V2, area: Rect, cx: &mut App) {
        let turned = self.grip.zip(self.sight(at, area)).and_then(|(grip, sight)| {
            let timer = self.desk.placement(Furnishing::Timer);
            grip.turned(sight, timer)
        });
        if let Some(length) = turned {
            clockwork::turn_timer(length, cx);
        }
    }

    /// Lets go of what is carried at the window point `at`. The timer starts for the project of a task or a project's card
    /// that is let go over it, which goes back to where it was. A sheet let go over the waste basket is thrown away.
    fn let_go(&mut self, vcx: &mut ViewMut<'_>, at: V2, area: Rect, cx: &mut App) {
        if self.hand_place() == HandPlace::Basket {
            let over_basket = self.sight(at, area).is_some_and(|sight| self.desk.is_over_basket(sight));
            let thrown = self.board.carried_sheet().filter(|_| over_basket);
            self.board.cancel();
            if let Some(sheet) = thrown {
                keeper(cx).throw_away(sheet, ChangeId::new(), cx);
                clockwork::play(Sound::Crumple, cx);
            }
            return self.come_back();
        }
        let over_timer = self.sight(at, area).and_then(|sight| self.room.thing_at(sight))
            == Some(Thing::Standing(Furnishing::Timer));
        if over_timer && let Some(project) = self.board.carried_project(keeper(cx).office(cx)) {
            self.board.cancel();
            take_up(Board::Project(project), cx);
            clockwork::start_work(cx);
            return;
        }
        self.carried_from = None;
        let on_calendar = self.sight(at, area).and_then(|sight| self.calendar.place_along(sight));
        let dropped = match on_calendar {
            Some(place) => self.board.let_go_on(place, vcx.host().path_case(), cx),
            None => self.board.let_go(cx),
        };
        match dropped {
            Some(Dropped::Open(to_open)) => self.to_open = Some(to_open),
            Some(Dropped::Done) | None => {}
        }
    }

    /// Typing looks for sheets; returns whether the key was for that.
    fn typed(&mut self, e: &KeyDownEvent, _: &mut App) -> bool {
        let search = self.board.search_mut();
        if Key::of(&e.keystroke) == Some(Key::Backspace) {
            return search.erase();
        }
        let typed = e.keystroke.key_char.as_deref().filter(|text| !text.contains(char::is_control));
        let taken = typed.is_some_and(|text| search.type_text(text));
        if taken {
            // Enter opens what is found.
            self.chosen = None;
        }
        taken
    }

    /// A key for what the keyboard is on; returns whether it does something.
    fn chosen_key(&mut self, vcx: &mut ViewMut<'_>, shortcut: KeyboardShortcut, cx: &mut App) -> bool {
        let area = vcx.core.viewport().body();
        let (key, shift) = (shortcut.key, shortcut.modifiers.shift);
        match (key, shift) {
            (Key::Tab, false) => self.choose_neighbor(Paging::On, area, cx),
            (Key::Tab, true) => self.choose_neighbor(Paging::Back, area, cx),
            (Key::Insert, false) => {
                self.to_open = self.board.new_task(None, cx);
                clockwork::play(Sound::Paper, cx);
            }
            (Key::Enter, false) => {
                let found = match &self.chosen {
                    None => return false,
                    Some(Stop::Calendar(place)) => Some(Use::Calendar(*place)),
                    Some(Stop::Board(pinned)) => self.use_of_pinned(pinned, cx),
                    Some(Stop::Document(paper)) => {
                        let paper = paper.clone();
                        let used =
                            if self.documents.is_held() { DocumentUse::PutBack } else { DocumentUse::Take(paper) };
                        self.viewer.go(Stand::Desk);
                        Some(Use::Document(used))
                    }
                    Some(Stop::Thing(thing)) => self.use_of(thing, cx),
                };
                if let Some(found) = found {
                    self.perform(vcx, found, cx);
                }
            }
            (Key::Enter, true) if let Some(Stop::Document(paper)) = &self.chosen => {
                self.open_document(paper.clone(), cx);
            }
            (Key::Enter, true) => {
                let Some(Stop::Thing(thing)) = &self.chosen else { return false };
                let Some(stand) = thing.close_stand() else { return false };
                self.viewer.go(stand);
            }
            (Key::Delete, false) => {
                let sheet = self.chosen.as_ref().and_then(|chosen| chosen.sheet(&self.board, cx));
                let Some(sheet) = sheet else { return false };
                self.choose_beside(cx);
                keeper(cx).throw_away(sheet, ChangeId::new(), cx);
                clockwork::play(Sound::Crumple, cx);
            }
            (_, true) => {
                let Some(turn) = Turn::of(key) else { return false };
                match self.chosen.clone() {
                    None => return false,
                    Some(Stop::Board(pinned)) => return self.board.nudge(&pinned, turn, self.calendar.day(), cx),
                    Some(Stop::Document(paper)) => {
                        let moved = self.documents.nudge(&paper, turn, vcx.host().path_case(), cx);
                        if moved {
                            clockwork::play(Sound::Paper, cx);
                        }
                        return moved;
                    }
                    Some(Stop::Calendar(_) | Stop::Thing(_)) => return false,
                }
            }
            _ => return false,
        }
        true
    }

    /// A key without Ctrl or Alt; returns whether it does something.
    fn plain_key(&mut self, vcx: &mut ViewMut<'_>, e: &KeyDownEvent, cx: &mut App) -> bool {
        let Some(key) = Key::of(&e.keystroke) else { return false };
        if let Some(turn) = Turn::of(key) {
            self.viewer.turn(turn);
            return true;
        }
        match key {
            Key::PageUp => self.turn_calendar(Paging::Back, cx),
            Key::PageDown => self.turn_calendar(Paging::On, cx),
            Key::Home => self.perform(vcx, Use::Today, cx),
            Key::Enter => {
                let Some(Found { board, sheet }) = self.board.first_found(cx) else { return false };
                self.switch_to(board, cx);
                self.to_open = sheet;
                clockwork::play(Sound::Paper, cx);
            }
            Key::Escape => {
                if self.documents.cancel() || self.documents.put_back() {
                    return true;
                }
                if self.chosen.take().is_some() || self.desk.cancel() {
                    return true;
                }
                if self.board.cancel() {
                    self.come_back();
                    return true;
                }
                if self.at_overview() {
                    return false;
                }
                self.viewer.go(Stand::Overview);
            }
            _ => return false,
        }
        true
    }
}

fn change_prefs(vcx: &mut ViewMut<'_>, cx: &mut App, mut f: impl FnMut(&mut OfficePrefs)) {
    vcx.host().change_views(cx, &mut |sections| PREFS.change(sections, &mut f));
}

//! One frame of the office: the viewer goes on for the time since the last frame, and the room is painted as they see
//! it. Frames are asked for only while the viewer moves and until the picture is sharp again, and one when the light
//! outside or a clock on the desk changes.

use crate::OfficeView;
use crate::board::{HandPlace, Pinned, ToOpen};
use crate::changes::look_again;
use crate::clockwork;
use crate::computer::{Extent, ScreenUse, Wish};
use crate::current::{badge, current};
use crate::dates::today;
use crate::desk::{Glasses, Reach};
use crate::disk::look_for_files;
use crate::documents::Onlooker;
use crate::editor::{Editor, Writing};
use crate::keeper::keeper;
use crate::model::{Board, Daylight, DeskPaper, Furnishing};
use crate::scout;
use crate::viewer::{Gait, Hand, Progress, Stand};
use crate::wall_calendar::Surroundings;
use filemar_audio::sound::Sound;
use filemar_fs::path::ItemLocation;
use filemar_ui_base::anim::{self, Motion};
use filemar_ui_base::geom::{Rect, V2};
use filemar_view::view_cx::{ListRequest, ViewEvent, ViewMut};
use filemar_view::view_roles::{FrameInfo, ViewPaint};
use gpui::space::glam::Vec2;
use gpui::space::{Pace, Ray, space_view};
use gpui::{AnyElement, App, Bounds, CursorStyle, Hitbox, IntoElement as _, Pixels, Styled as _, Window, canvas};
use std::time::Duration;

/// How much later (seconds) than wanted the next frame may come by itself.
const TOO_LATE: f64 = 0.1;

/// The room as one frame shows it, laid out.
pub(crate) struct Picture {
    element: AnyElement,
    /// Whether the next frame looks different even if nothing happens until then.
    goes_on: bool,
}

impl ViewPaint for OfficeView {
    fn prepaint(&mut self, vcx: &mut ViewMut<'_>, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let area = Rect::from_bounds(bounds);
        vcx.core.viewport_mut().set_body(area);
        vcx.core.viewport_mut().set_origin(area.min);
        self.frame = None;
        if !area.is_positive() {
            return;
        }
        clockwork::is_seen(cx);
        clockwork::follow_office(cx);
        look_again(vcx.host(), cx);
        self.use_computer(vcx, window, cx);
        let now = anim::now();
        if let Some(turn) = self.pointer.turn(now)
            && self.editor.is_none()
            && !self.documents.is_held()
        {
            let hand = if cx.has_active_drag() { Hand::Files } else { Hand::Free };
            self.viewer.turn_at_edge(turn, hand);
        }
        if self.viewer.stand() != Stand::Desk {
            self.documents.put_back();
        }
        self.desk.set_frames(keeper(cx).office(cx).frames.count);
        self.viewer.find(self.desk.arrangement());
        let progress = self.viewer.step(now, aspect(area), gait(self.motion));
        if progress == Progress::Going {
            self.unrest.stir(now);
        }
        let pace = self.unrest.pace(now);
        // What is in the hand stays under the pointer while the viewer moves.
        if progress != Progress::Arrived
            && self.board.is_carrying()
            && let Some(sight) = self.pointer.at().and_then(|at| self.sight(at, area))
        {
            self.board.carry(sight, self.hand_place());
        }
        self.change_editor(vcx, window, cx);
        let Some(camera) = self.viewer.camera() else { return };
        let held = self.editor.as_ref().map(|editor| {
            let place = editor.pinned(cx).and_then(|pinned| match pinned {
                // Over the desk the project is described on the paper that lies there.
                Pinned::ProjectCard if self.viewer.stand() == Stand::Desk => self.documents.place_of(&DeskPaper::About),
                pinned => self.board.place_of(&pinned),
            });
            editor.held(camera, area, place, cx)
        });
        // While things are placed, nothing on them can be used.
        let is_placing = self.is_placing();
        let screen_use = self.screen_use();
        let scale = window.scale_factor();
        let onlooker = Onlooker { camera, area, scale, now, motion: self.motion, tags: self.board.tags() };
        let (documents, papers_move) = self.documents.lay(current(cx), &onlooker, vcx, cx);
        let around = Surroundings {
            board: current(cx),
            search: self.board.search(),
            hours: self.board.hours(),
            tags: self.board.tags(),
        };
        let calendar = self.calendar.hang(around, self.desk.placement(Furnishing::WallCalendar), scale, cx);
        let way = self.desk.placement(Furnishing::Pinboard);
        let (pinboard, sheets_move) = self.board.hang(scale, held, way, now, self.motion, cx);
        let papers_move = papers_move || sheets_move;
        if papers_move {
            self.unrest.stir(now);
        }
        let pad = self.pad.lay(badge(cx), scale);
        let pictures = self.pictures.stand(&self.desk, scale, vcx, cx);
        let season = clockwork::prefs(cx).season;
        let seasons = self.seasons.hang(self.desk.placement(Furnishing::SeasonsPicture), season, scale, cx);
        let papers = [calendar, pinboard, documents, pad, pictures, seasons];
        let extent = match self.viewer.stand() {
            Stand::Screen => Extent::Full(area.size()),
            _ => Extent::InRoom,
        };
        let screen = self.computer.screen(extent);
        let suggestions = scout::suggestions(vcx.host(), cx).len();
        let glasses = if self.viewer.stand() == Stand::Reading { Glasses::Worn } else { Glasses::OnDesk };
        if std::mem::replace(&mut self.glasses, glasses) != glasses {
            clockwork::play(glasses.sound(), cx);
        }
        let desk = self.desk.look(camera.eye(), glasses, self.motion, cx);
        let daylight = Daylight::now();
        let space =
            self.room.space((daylight, season.season(today())), &papers, self.computer.power(), screen, desk, cx);
        let brightness = self.room.brightness(daylight);
        let on_screen = self.computer.element(screen_use, extent, suggestions, brightness, self.motion, cx);
        let mut view = space_view(space, camera).pace(pace).size_full().sheet(screen, on_screen);
        let is_close = self.viewer.stand() == Stand::Near(Furnishing::Timer) && !is_placing;
        let reach = if is_close { Reach::Close } else { Reach::Far };
        for (sheet, element) in self.desk.elements(reach, self.motion, cx) {
            view = view.sheet(sheet, element);
        }
        for (sheet, content) in papers.iter().flat_map(|papers| &papers.contents) {
            let content = content.clone();
            let paint = move |bounds, (), window: &mut Window, cx: &mut App| {
                content.print.paint(bounds, content.width, window, cx);
            };
            view = view.sheet(*sheet, canvas(|_, _, _| (), paint).size_full());
        }
        if let Some(editor) = &self.editor {
            view = view.sheet(editor.sheet(), editor.element());
        }
        let mut element = view.into_any_element();
        element.prepaint_as_root(bounds.origin, bounds.size.into(), window, cx);
        let goes_on = progress != Progress::Arrived || papers_move || pace == Pace::Moving;
        self.frame = Some(Picture { element, goes_on });
    }

    fn paint(
        &mut self,
        vcx: &mut ViewMut<'_>,
        bounds: Bounds<Pixels>,
        frame: FrameInfo,
        hitbox: Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(mut picture) = self.frame.take() else { return };
        let screen = self.computer.lasts(self.screen_use(), self.motion);
        let wait = screen.into_iter().fold(Daylight::lasts().min(self.desk.lasts(self.motion, cx)), Duration::min);
        let next = frame.now + wait.as_secs_f64();
        // Another one only where that comes too late, for a timer just started for example.
        if self.next_look.is_none_or(|at| frame.now >= at || next + TOO_LATE < at) {
            self.next_look = Some(next);
            vcx.repaint_after(wait);
        }
        picture.element.paint(window, cx);
        if self.editor.is_none() {
            self.frame_chosen(Rect::from_bounds(bounds), vcx.core.palette().accent, window);
        }
        if let Some(cursor) = self.cursor(Rect::from_bounds(bounds), cx) {
            window.set_cursor_style(cursor, &hitbox);
        }
        if picture.goes_on || frame.more {
            anim::request_frame(window, cx);
        }
    }
}

impl OfficeView {
    /// The ray from the viewer's eyes to what is seen at the window point `at`.
    pub(crate) fn sight(&self, at: V2, area: Rect) -> Option<Ray> {
        let at = in_picture(at, area);
        Some(self.viewer.camera()?.ray(Vec2::new(at.x, -at.y), aspect(area)))
    }

    /// While things are placed, nothing on the screen can be used.
    fn screen_use(&self) -> ScreenUse {
        if self.is_placing() { ScreenUse::Blocked } else { ScreenUse::Open }
    }

    /// Where the user holds what they carry.
    pub(crate) fn hand_place(&self) -> HandPlace {
        if self.viewer.stand() == Stand::UnderDesk { HandPlace::Basket } else { HandPlace::Board }
    }

    /// Goes to the computer if something there is wanted, and does what the user asked for on its screen.
    fn use_computer(&mut self, vcx: &mut ViewMut<'_>, window: &mut Window, cx: &mut App) {
        for wish in self.computer.take_wishes(cx) {
            match wish {
                Wish::Approach if self.viewer.stand().is_at_computer() => {}
                Wish::Approach => self.viewer.go(Stand::Near(Furnishing::Monitor)),
                Wish::SwitchExtent if self.viewer.stand() == Stand::Screen => {
                    self.viewer.go(Stand::Near(Furnishing::Monitor));
                }
                Wish::SwitchExtent => self.viewer.go(Stand::Screen),
                Wish::Leave if self.viewer.stand() == Stand::Screen => {
                    self.viewer.go(Stand::Near(Furnishing::Monitor));
                }
                Wish::Leave => {
                    window.focus(vcx.core.focus(), cx);
                    self.viewer.go(Stand::Overview);
                }
                Wish::SwitchOff => {
                    self.take_keys_back(vcx, window, cx);
                    self.switch_computer_off(cx);
                    if self.viewer.stand() == Stand::Screen {
                        self.viewer.go(Stand::Near(Furnishing::Monitor));
                    }
                }
                Wish::Sleep => {
                    self.take_keys_back(vcx, window, cx);
                    self.computer.sleep();
                }
                Wish::OpenFiles(files) => {
                    let places = files.iter().cloned().map(ItemLocation::from).collect();
                    vcx.emit(ViewEvent::Opened(files));
                    vcx.request(ListRequest::OpenFiles(places));
                }
                Wish::OpenPlace(place) => vcx.emit(ViewEvent::OpenInNewTab(place)),
            }
        }
        self.computer.wake(vcx.host(), window, cx);
        if let Some(visit) = self.to_show.take() {
            self.computer.show(visit, vcx.host(), window, cx);
        }
        if let Some(visit) = self.to_visit.take() {
            // Before the full screen the user sees all of it already.
            if self.viewer.stand() != Stand::Screen {
                self.viewer.go(Stand::Near(Furnishing::Monitor));
            }
            self.computer.visit(visit, vcx.host(), window, cx);
        }
        let project = current(cx).project();
        if self.looked_for != project {
            self.looked_for = project;
            if let Some(project) = project {
                look_for_files(project, cx);
            }
        }
    }

    pub(crate) fn switch_computer_off(&mut self, cx: &App) {
        clockwork::play(Sound::ComputerOff, cx);
        self.computer.switch_off();
    }

    /// The keys go to the office again if the computer had them.
    fn take_keys_back(&self, vcx: &ViewMut<'_>, window: &mut Window, cx: &mut App) {
        if self.computer.has_keys(window, cx) {
            window.focus(vcx.core.focus(), cx);
        }
    }

    /// Puts back the sheet the user is done with and takes the next one.
    fn change_editor(&mut self, vcx: &mut ViewMut<'_>, window: &mut Window, cx: &mut App) {
        match self.editor.as_ref().map(|editor| editor.writing(cx)) {
            None | Some(Writing::GoesOn) => {}
            Some(Writing::Done) => self.close_editor(vcx, window, cx),
            Some(Writing::Leads(project)) => {
                self.close_editor(vcx, window, cx);
                self.switch_to(Board::Project(project), cx);
            }
            Some(Writing::ToDesk) => {
                self.close_editor(vcx, window, cx);
                self.viewer.go(Stand::Desk);
            }
            Some(Writing::ToTimes(project)) => {
                self.close_editor(vcx, window, cx);
                self.to_open = Some(ToOpen::Times(project));
            }
        }
        if let Some(to_open) = self.to_open.take() {
            self.editor = Editor::open(to_open, self.board.hours(), self.board.tags(), window, cx);
        }
    }

    /// Puts back the sheet the user writes on.
    pub(crate) fn close_editor(&mut self, vcx: &mut ViewMut<'_>, window: &mut Window, cx: &mut App) {
        if let Some(sound) = self.editor.take().and_then(|editor| editor.put_back_sound(cx)) {
            clockwork::play(sound, cx);
        }
        window.focus(vcx.core.focus(), cx);
        vcx.notify();
    }

    fn cursor(&self, area: Rect, cx: &App) -> Option<CursorStyle> {
        if self.pointer.drags()
            || self.board.is_carrying()
            || self.documents.is_dragged()
            || self.desk.is_moving()
            || self.grip.is_some()
        {
            return Some(CursorStyle::ClosedHand);
        }
        let sight = self.sight(self.pointer.at()?, area)?;
        if self.is_placing() {
            return self.placing_cursor(sight);
        }
        self.use_along(sight, cx).map(|_| CursorStyle::PointingHand)
    }
}

/// How many times the picture is as wide as high.
pub(crate) fn aspect(area: Rect) -> f32 {
    area.width() / area.height()
}

/// Where the window point `at` lies in the picture: x to the right, y down, each from -1 to 1.
pub(crate) fn in_picture(at: V2, area: Rect) -> Vec2 {
    let from_middle = at - area.center();
    Vec2::new(from_middle.x / area.width(), from_middle.y / area.height()) * 2.0
}

pub(crate) fn gait(motion: Motion) -> Gait {
    if motion.transitions_off() { Gait::AtOnce } else { Gait::Smooth }
}

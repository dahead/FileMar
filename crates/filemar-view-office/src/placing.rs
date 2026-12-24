//! Placing the things in the room, which the tape measure on the desk begins and ends. Every furnishing is dragged over
//! what it stands on, and the wheel over it turns it; none is used meanwhile. With the keyboard, Tab goes through them,
//! Shift with an arrow key moves the chosen one, and Shift with Page Up or Page Down turns it. Esc ends placing.

use crate::OfficeView;
use crate::clockwork;
use crate::desk::{Handling, Moved};
use crate::focus::Stop;
use crate::keeper::keeper;
use crate::model::{Arrangement, ChangeId, Furnishing, Paging, Place};
use crate::prefs::PREFS;
use crate::room::Thing;
use crate::viewer::Turn;
use filemar_audio::sound::Sound;
use filemar_core::keys::{Key, KeyboardShortcut, Modifiers};
use filemar_view::view_cx::ViewMut;
use filemar_view::view_host::ViewHost;
use gpui::space::Ray;
use gpui::{App, CursorStyle};

/// The user turns a furnishing step by step, which is taken back as one.
pub(crate) struct Turning {
    thing: Furnishing,
    change: ChangeId,
    /// What the wheel went on without making a whole step.
    rest: f32,
}

impl OfficeView {
    pub(crate) fn is_placing(&self) -> bool {
        self.desk.handling() == Handling::Placing
    }

    /// Begins or ends placing things.
    pub(crate) fn switch_placing(&mut self, cx: &App) {
        self.chosen = None;
        self.turning = None;
        self.documents.put_back();
        let sound = match self.desk.switch_handling() {
            Handling::Placing => Sound::TapeOut,
            Handling::Using => Sound::TapeBack,
        };
        clockwork::play(sound, cx);
    }

    /// The furnishing `sight` meets.
    pub(crate) fn furnishing_at(&self, sight: Ray) -> Option<Furnishing> {
        self.room.thing_at(sight)?.furnishing()
    }

    /// A click while things are placed: it chooses what the keys move, and on the tape measure ends placing.
    pub(crate) fn click_placing(&mut self, sight: Ray, cx: &App) {
        match self.furnishing_at(sight) {
            Some(Furnishing::TapeMeasure) => self.switch_placing(cx),
            Some(thing) => self.chosen = Some(Stop::Thing(Thing::Standing(thing))),
            None => {}
        }
    }

    /// Lets go of the furnishing in the hand, if there is one; returns whether there was.
    pub(crate) fn put_down(&mut self, vcx: &mut ViewMut<'_>, cx: &mut App) -> bool {
        let Some(thing) = self.desk.held() else { return false };
        clockwork::play(thing.put_down_sound(), cx);
        let moved = self.desk.put_down();
        keep(vcx, moved, ChangeId::new(), cx);
        true
    }

    /// The wheel turns the furnishing in the hand, or else the one `sight` meets; returns whether there is one.
    pub(crate) fn turn_by_wheel(&mut self, vcx: &mut ViewMut<'_>, sight: Ray, notches: f32, cx: &mut App) -> bool {
        let thing = self.desk.held().or_else(|| self.furnishing_at(sight)).filter(|thing| thing.turns());
        if let Some(thing) = thing {
            self.turn_furnishing(vcx, thing, notches, cx);
        }
        thing.is_some()
    }

    fn turn_furnishing(&mut self, vcx: &mut ViewMut<'_>, thing: Furnishing, steps: f32, cx: &mut App) {
        let going_on = self.turning.take().filter(|turning| turning.thing == thing);
        let mut turning = going_on.unwrap_or_else(|| Turning { thing, change: ChangeId::new(), rest: 0.0 });
        let all = turning.rest + steps;
        turning.rest = all.fract();
        let whole = all.trunc() as i8;
        if whole != 0 {
            let moved = self.desk.turn(thing, whole);
            keep(vcx, moved, turning.change, cx);
        }
        self.turning = Some(turning);
    }

    /// A key while things are placed; returns whether it does something.
    pub(crate) fn placing_key(&mut self, vcx: &mut ViewMut<'_>, shortcut: KeyboardShortcut, cx: &mut App) -> bool {
        const STEP: f32 = 0.03;
        let area = vcx.core.viewport().body();
        let Modifiers { ctrl: false, alt: false, cmd: false, shift } = shortcut.modifiers else { return false };
        let chosen = match &self.chosen {
            Some(Stop::Thing(thing)) => thing.furnishing(),
            Some(Stop::Calendar(_) | Stop::Board(_) | Stop::Document(_)) | None => None,
        };
        match (shortcut.key, shift) {
            (Key::Tab, false) => self.choose_neighbor(Paging::On, area, cx),
            (Key::Tab, true) => self.choose_neighbor(Paging::Back, area, cx),
            (Key::Enter, false) if chosen == Some(Furnishing::TapeMeasure) => self.switch_placing(cx),
            (Key::Escape, false) => {
                if !self.desk.cancel() && self.chosen.take().is_none() {
                    self.switch_placing(cx);
                }
            }
            (Key::PageUp | Key::PageDown, true) => {
                let Some(thing) = chosen else { return false };
                self.turn_furnishing(vcx, thing, if shortcut.key == Key::PageUp { 1.0 } else { -1.0 }, cx);
            }
            (key, true) => {
                let (Some(thing), Some(turn)) = (chosen, Turn::of(key)) else { return false };
                let (right, near) = match turn {
                    Turn::Left => (-STEP, 0.0),
                    Turn::Right => (STEP, 0.0),
                    Turn::Up => (0.0, -STEP),
                    Turn::Down => (0.0, STEP),
                };
                let moved = self.desk.shift(thing, right, near);
                self.turning = None;
                if moved.is_some() {
                    clockwork::play(thing.put_down_sound(), cx);
                }
                keep(vcx, moved, ChangeId::new(), cx);
            }
            (key, false) => return Turn::of(key).is_some_and(|turn| self.viewer.turn(turn)),
        }
        true
    }

    /// The pointer over what `sight` meets while things are placed.
    pub(crate) fn placing_cursor(&self, sight: Ray) -> Option<CursorStyle> {
        self.furnishing_at(sight).map(|thing| match thing {
            Furnishing::TapeMeasure => CursorStyle::PointingHand,
            _ => CursorStyle::OpenHand,
        })
    }
}

/// Keeps how a furnishing was moved, as a part of `change` that can be taken back.
fn keep(vcx: &mut ViewMut<'_>, moved: Option<Moved>, change: ChangeId, cx: &mut App) {
    let Some(Moved { thing, before, after }) = moved else { return };
    put_back(vcx.host(), thing, after, cx);
    keeper(cx).moved(change, thing, before, after, cx);
}

/// Puts `thing` at `place`, where it was or is now.
pub(crate) fn put_back(host: &'static dyn ViewHost, thing: Furnishing, place: Place, cx: &mut App) {
    let put = |desk: &mut Arrangement| *desk = desk.held(thing, place);
    host.change_views(cx, &mut |sections| PREFS.change(sections, |prefs| put(&mut prefs.desk)));
}

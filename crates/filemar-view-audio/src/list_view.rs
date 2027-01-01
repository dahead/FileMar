//! The audio view behind [`ListView`](filemar_view::view_roles::ListView). Its mouse is the list's own rows on
//! the tiles' grid: presses, moves, releases and the wheel are handed on, but the bare wheel over the button of the
//! track in the player, which changes the loudness by a step per notch. Its keys are the list's too. Its own
//! are the zoom, which steps through the view's tile widths and keeps the chosen one in the view's section of the
//! settings, the place of the rename field on a tile, its workers' answers, and the player: a plain click on a
//! track's tile plays it from the start beside selecting it, the round button of the tile in the player pauses
//! the track or lets it go on (a single press is the button's alone, so it neither selects nor opens the item), a
//! plain click on the paused tile lets it go on too, one into the waveform or the spectrum of the track in the
//! player jumps to that place, Esc ends what plays, a double click (which opens the item in its program, also on
//! the button) ends the track its first click started and pauses any other, the list's tab giving way to another
//! one pauses the track the view started, and leaving the folder or the view ends it (by dropping its `Started`).
//! Its one command flips between spectrum and waveform.

use super::{AudioWall, ByClick, PREFS, Started};
use crate::model::{AudioPrefs, SoundPicture, TILE_SIZES, TrackKey, VolumeWheel, WheelTurn};
use crate::paint::{button_sign, track_in, wave_hit};
use crate::tracks::TrackMsg;
use crate::waves::WaveMsg;
use filemar_core::keys::Key;
use filemar_core::zoom::{ZoomChange, ZoomLevel};
use filemar_fs::listing::{ItemIx, Row};
use filemar_ui_base::geom::{Rect, V2};
use filemar_ui_base::keys::Pressed;
use filemar_view::media_tiles::{self, ButtonSign, TileWidth};
use filemar_view::view_cmd::{ContextSlot, ViewCmd, ViewCmdSpec};
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_host::{Phase, TrackPosition};
use filemar_view::view_link::ViewMsg;
use filemar_view::view_mouse::{PressTo, RowsMove, ViewMouse};
use filemar_view::view_roles::{
    FrameInfo, ItemTargets, KeyUse, ListChange, RenameAt, ViewCommands, ViewDrop, ViewKeys, ViewLife, ViewPaint,
    ViewQueries, ViewRename,
};
use gpui::Window;
use gpui::{
    App, Bounds, Hitbox, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, ScrollDelta,
    ScrollEvent,
};

impl ViewPaint for AudioWall {
    fn paint(
        &mut self,
        vcx: &mut ViewMut<'_>,
        bounds: Bounds<Pixels>,
        _: FrameInfo,
        hitbox: Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.paint_frame(vcx, bounds, hitbox, window, cx);
    }
}

impl ViewMouse for AudioWall {
    fn press_to(&mut self, vcx: &mut ViewMut<'_>, e: &MouseDownEvent, _: &mut App) -> PressTo {
        if e.button == MouseButton::Left {
            // A double click opens the item in its program, also on the button, which the first click may have
            // brought up under the pointer: the player does not sound beside that. The track its first click
            // started ends, any other one pauses.
            if e.click_count >= 2 {
                let audio = vcx.host().audio();
                match self.by_click.take() {
                    Some(ByClick::Started) => {
                        audio.stop();
                        self.started = None;
                    }
                    Some(ByClick::Resumed) | None => {
                        if audio.state().active().is_some_and(|now| now.phase() != Phase::Paused) {
                            audio.pause();
                        }
                    }
                }
                vcx.notify();
            } else if let Some(key) = self.button_under(vcx, V2::from_point(e.position)) {
                // A press on a tile's button is the button's alone: it neither selects nor opens nor drags the item.
                self.pressed = Some(key);
                return PressTo::Taken;
            }
        }
        PressTo::Rows
    }

    fn captures(&self, button: MouseButton) -> bool {
        button == MouseButton::Left
    }

    /// Hover over the tiles, or a drag (the rubber band, the scroll bar) that goes on outside the list.
    fn mouse_move(&mut self, _: &mut ViewMut<'_>, e: &MouseMoveEvent, over: bool, _: &mut App) -> Option<RowsMove> {
        let left = e.pressed_button == Some(MouseButton::Left);
        Some(if over || left { RowsMove::Move { left } } else { RowsMove::Exit })
    }

    /// A release on the button the press went down on is its click. Any other release is the rows', after this:
    /// the row they hold pressed, if any, is still known here, and it is gone once the press became a drag.
    fn mouse_up(&mut self, vcx: &mut ViewMut<'_>, e: &MouseUpEvent, _: &mut App) -> bool {
        if e.button != MouseButton::Left {
            return false;
        }
        let at = V2::from_point(e.position);
        self.by_click = None;
        if let Some(pressed) = self.pressed.take() {
            if self.button_under(vcx, at).is_some_and(|key| key == pressed) {
                self.button_clicked(vcx);
            }
            return false;
        }
        let plain_click = e.click_count == 1 && !e.modifiers.modified();
        if plain_click && let Some(row) = vcx.core.pointer().pressed {
            self.by_click = self.clicked(vcx, row, at);
        }
        true
    }

    /// Over the button of the track in the player the bare wheel changes the loudness, a step per notch.
    /// Everywhere else, and with a modifier held (Ctrl zooms), it is the list's.
    fn wheel(&mut self, vcx: &mut ViewMut<'_>, e: &ScrollEvent, cx: &mut App) -> bool {
        let over_player_button = !e.modifiers.modified()
            && self
                .button_under(vcx, V2::from_point(e.position))
                .is_some_and(|key| vcx.host().audio().state().active().is_some_and(|now| *now.track() == key.path));
        if !over_player_button {
            self.volume_wheel = VolumeWheel::default();
            return true;
        }
        let turn = match e.delta {
            ScrollDelta::Lines(d) => WheelTurn::lines(d.y),
            ScrollDelta::Pixels(d) => WheelTurn::pixels(f32::from(d.y)),
        };
        if let Some(volume) = self.volume_wheel.turned(turn).and_then(|step| step.from(self.prefs.volume)) {
            vcx.host().change_views(cx, &mut |views| PREFS.change(views, |p| p.volume = volume));
            self.prefs = PREFS.get(vcx.host().view_sections(cx));
            vcx.host().audio().set_volume(self.prefs.volume);
        }
        false
    }
}

impl AudioWall {
    /// The tile of `row` in the window.
    fn tile_of(vcx: &ViewMut<'_>, row: Row) -> Rect {
        let viewport = vcx.core.viewport();
        viewport.layout().item_rect(row).translate(viewport.origin())
    }

    /// The track whose button is at window point `p`: the button of the hovered tile, which only the tile of the
    /// track in the player has (playing or paused).
    fn button_under(&self, vcx: &ViewMut<'_>, p: V2) -> Option<TrackKey> {
        let row = vcx.core.pointer().hovered?;
        let key = track_in(vcx, row)?;
        let in_player = vcx.host().audio().state().active().is_some_and(|now| *now.track() == key.path);
        (in_player && media_tiles::button_hit(Self::tile_of(vcx, row), p)).then_some(key)
    }

    /// A click on the button of the track in the player: it pauses or goes on.
    fn button_clicked(&mut self, vcx: &mut ViewMut<'_>) {
        let audio = vcx.host().audio();
        match audio.state().active().map(|now| button_sign(now.phase())) {
            Some(ButtonSign::Pause) => audio.pause(),
            Some(ButtonSign::Play) => audio.resume(),
            None => {}
        }
        vcx.notify();
    }

    /// A plain click on the tile in `row`, released at `at`, beside what the list does with it (it selects the
    /// item); returns what it did to the player. A track that is not in the player plays from its start. In the
    /// tile of the track in the player a click into the waveform or the spectrum jumps to the place clicked;
    /// elsewhere it lets a paused track go on and leaves a playing one alone, which only its button pauses.
    fn clicked(&mut self, vcx: &mut ViewMut<'_>, row: Row, at: V2) -> Option<ByClick> {
        let key = track_in(vcx, row)?;
        let audio = vcx.host().audio();
        let state = audio.state();
        let Some(now) = state.active().filter(|now| *now.track() == key.path) else {
            audio.set_volume(self.prefs.volume);
            // The track started before, if it still plays, ends by the new one taking its place.
            self.started = Some(Started::play(key.path, audio));
            vcx.notify();
            return Some(ByClick::Started);
        };
        let length = now.length().or(self.tracks.info(&key).and_then(|info| info.tags.length));
        if let Some((fraction, length)) = wave_hit(Self::tile_of(vcx, row), at).zip(length) {
            audio.seek(TrackPosition::at_fraction(fraction, length));
            vcx.notify();
            return None;
        }
        if now.phase() != Phase::Paused {
            return None;
        }
        audio.resume();
        vcx.notify();
        Some(ByClick::Resumed)
    }
}

impl ViewKeys for AudioWall {
    /// Esc ends what plays; every other key is the list's.
    fn key_down(&mut self, vcx: &mut ViewMut<'_>, e: &KeyDownEvent, _: &mut Window, _: &mut App) -> KeyUse {
        let escape = Key::of(&e.keystroke) == Some(Key::Escape) && !e.keystroke.modifiers.modified();
        let audio = vcx.host().audio();
        if escape && audio.state().active().is_some() {
            audio.stop();
            self.started = None;
            vcx.notify();
            return KeyUse::Used;
        }
        KeyUse::ListKeys
    }
}

impl ViewDrop for AudioWall {}

impl AudioWall {
    /// The tile width after `change`: a step through the view's widths, or the width the view starts with;
    /// `None` where nothing changes.
    fn zoomed(&self, change: ZoomChange) -> Option<TileWidth> {
        TILE_SIZES.change(self.prefs.tile(), AudioPrefs::default().tile(), change)
    }
}

impl ViewCommands for AudioWall {
    fn zoom(&mut self, vcx: &mut ViewMut<'_>, change: ZoomChange, cx: &mut App) -> bool {
        if let Some(tile) = self.zoomed(change) {
            vcx.host().change_views(cx, &mut |views| PREFS.change(views, |p| p.set_tile(tile)));
            self.prefs = PREFS.get(vcx.host().view_sections(cx));
            vcx.notify();
        }
        true
    }

    fn can_zoom(&self, _: &ViewRead<'_>, change: ZoomChange) -> Option<bool> {
        Some(self.zoomed(change).is_some())
    }

    /// The tile width against the width the view starts with.
    fn zoom_level(&self, _: &ViewRead<'_>) -> Option<ZoomLevel> {
        Some(ZoomLevel::of(self.prefs.tile().as_points(), AudioPrefs::default().tile().as_points()))
    }

    fn command_state(&self, _: &ViewRead<'_>, cmd: ViewCmd) -> Option<bool> {
        AudioCmd::of(cmd).map(|AudioCmd::Spectrum| true)
    }
}

/// The audio view's commands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum AudioCmd {
    /// The spectrum in place of the waveform (a setting the window flips).
    Spectrum,
}

filemar_view::view_commands!(AudioCmd in crate::ID {
    [Spectrum] = 0, "MusicSpectrum", filemar_i18n::tr_mark!("cmd.music_spectrum");
});

/// The audio view's commands in View menu order.
pub(super) const COMMANDS: &[ViewCmdSpec] = &[AudioCmd::Spectrum
    .spec()
    .context(&[ContextSlot::Look])
    .toggles(filemar_view::setting_toggle!(PREFS, picture is SoundPicture::Spectrum))];

impl ViewLife for AudioWall {
    /// The loudness is the player's from here on, also for a track that plays.
    fn settings_changed(&mut self, vcx: &mut ViewMut<'_>, cx: &mut App) {
        self.prefs = PREFS.get(vcx.host().view_sections(cx));
        vcx.host().audio().set_volume(self.prefs.volume);
    }

    fn receive(&mut self, vcx: &mut ViewMut<'_>, msg: ViewMsg, _: &mut App) {
        match msg.downcast::<TrackMsg>() {
            Ok(msg) => self.tracks.take(vcx, *msg),
            Err(msg) => {
                if let Ok(msg) = msg.downcast::<WaveMsg>() {
                    self.waves.take(vcx, *msg);
                }
            }
        }
    }

    fn on_change(&mut self, vcx: &mut ViewMut<'_>, change: &ListChange<'_>, _: &mut App) {
        match change {
            ListChange::Leaving(_) => {
                self.tracks.folder_left();
                self.waves.left();
                self.started = None;
            }
            ListChange::Hidden => {
                // The track goes on when the user comes back and clicks its button.
                let audio = vcx.host().audio();
                let playing = |started: &Started| {
                    audio
                        .state()
                        .active()
                        .is_some_and(|now| now.track() == started.track() && now.phase() != Phase::Paused)
                };
                if self.started.as_ref().is_some_and(playing) {
                    audio.pause();
                }
            }
            ListChange::Applied(_) | ListChange::FoldersChanged(_) => {}
        }
    }

    fn leave(&mut self, _: &mut ViewMut<'_>, window: &mut Window) {
        self.tracks.release(window);
        self.waves.left();
        self.started = None;
    }
}

impl ViewQueries for AudioWall {}

impl ItemTargets for AudioWall {}

impl ViewRename for AudioWall {
    fn rename_at(&self, vcx: &ViewRead<'_>, item: ItemIx) -> RenameAt {
        media_tiles::rename_field(vcx, item)
    }
}

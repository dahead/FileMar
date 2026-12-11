//! The audio view behind [`ListView`](filemar_view::view_roles::ListView). Its mouse is the list's own rows on
//! the tiles' grid: presses, moves, releases and the wheel are all handed on. Its keys are the list's too. Its own
//! are the zoom, which steps through the view's tile widths and keeps the chosen one in the view's section of the
//! settings, the place of the rename field on a tile, its workers' answers, and the player: a plain click on a
//! track's tile plays it from its start, pauses it, lets it go on or jumps to the clicked place of its waveform,
//! Esc and a double click (which opens the track in its program) end what plays, and leaving the folder or the
//! view ends the track the view started (by dropping its `Started`).

use super::{AudioWall, PREFS, Started};
use crate::model::TILE_SIZES;
use crate::paint::{track_in, wave_hit};
use crate::tracks::TrackMsg;
use crate::waves::WaveMsg;
use filemar_core::keys::Key;
use filemar_core::zoom::ZoomStep;
use filemar_fs::listing::{ItemIx, Row};
use filemar_ui_base::geom::V2;
use filemar_ui_base::keys::Pressed;
use filemar_view::media_tiles;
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
    App, Bounds, Hitbox, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
    ScrollWheelEvent,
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
        // A double click opens the item in its program: the player does not sound beside that.
        if e.button == MouseButton::Left && e.click_count >= 2 {
            vcx.host().audio().stop();
            self.started = None;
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

    /// The rows take the release after this: the row they hold pressed, if any, is still known here, and it is
    /// gone once the press became a drag.
    fn mouse_up(&mut self, vcx: &mut ViewMut<'_>, e: &MouseUpEvent, _: &mut App) -> bool {
        let plain_click = e.button == MouseButton::Left && e.click_count == 1 && !e.modifiers.modified();
        if plain_click && let Some(row) = vcx.core.pointer().pressed {
            self.clicked(vcx, row, V2::from_point(e.position));
        }
        e.button == MouseButton::Left
    }

    fn wheel(&mut self, _: &mut ViewMut<'_>, _: &ScrollWheelEvent, _: &mut App) -> bool {
        true
    }
}

impl AudioWall {
    /// A plain click on the tile in `row`, released at `at`: the tile of the track in the player pauses it, lets
    /// it go on or, in its waveform, jumps to the place clicked; another track's tile plays that track from its
    /// start. A click on any other tile is the list's alone.
    fn clicked(&mut self, vcx: &mut ViewMut<'_>, row: Row, at: V2) {
        let Some(key) = track_in(vcx, row) else { return };
        let audio = vcx.host().audio();
        let state = audio.state();
        match state.active().filter(|now| *now.track() == key.path) {
            Some(now) => {
                let viewport = vcx.core.viewport();
                let tile = viewport.layout().item_rect(row).translate(viewport.origin());
                let length = now.length().or(self.tracks.info(&key).and_then(|info| info.tags.length));
                match (wave_hit(tile, at).zip(length), now.phase()) {
                    (Some((fraction, length)), _) => audio.seek(TrackPosition::at_fraction(fraction, length)),
                    (None, Phase::Starting | Phase::Playing) => audio.pause(),
                    (None, Phase::Paused) => audio.resume(),
                }
            }
            None => {
                audio.set_volume(self.prefs.volume);
                // The track started before, if it still plays, ends by the new one taking its place.
                self.started = Some(Started::play(key.path, audio));
            }
        }
        vcx.notify();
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

impl ViewCommands for AudioWall {
    fn zoom(&mut self, vcx: &mut ViewMut<'_>, step: ZoomStep, cx: &mut App) -> bool {
        if let Some(tile) = TILE_SIZES.step(self.prefs.tile(), step) {
            vcx.host().change_views(cx, &mut |views| PREFS.change(views, |p| p.set_tile(tile)));
            self.prefs = PREFS.get(vcx.host().view_sections(cx));
            vcx.notify();
        }
        true
    }

    fn can_zoom(&self, _: &ViewRead<'_>, step: ZoomStep) -> Option<bool> {
        Some(TILE_SIZES.step(self.prefs.tile(), step).is_some())
    }
}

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

    fn on_change(&mut self, _: &mut ViewMut<'_>, change: &ListChange<'_>, _: &mut App) {
        match change {
            ListChange::Leaving(_) => {
                self.tracks.folder_left();
                self.waves.left();
                self.started = None;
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

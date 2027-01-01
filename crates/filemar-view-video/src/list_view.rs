//! The video view behind [`ListView`](filemar_view::view_roles::ListView). Its mouse is the list's own rows on
//! the tiles' grid: presses, moves, releases and the wheel are all handed on. Its keys are the list's too. Its own
//! are the zoom, which steps through the view's tile widths and keeps the chosen one in the view's section of the
//! settings, the place of the rename field on a tile, what the hover preview needs (its workers' answers, a
//! repaint for every move of the pointer over a video, and its end when the folder or the view is left) and
//! playback: a plain click on a video's tile plays the video there beside selecting it, the round button of the
//! tile in the player pauses the video or lets it go on (a single press is the button's alone, so it neither selects
//! nor opens the item), a plain click on the paused tile lets it go on too, one on the progress line of the
//! playing tile jumps to that place, Esc and a double click (which opens the video in its program, also on the
//! button) end it, the list's tab giving way to another one pauses it, and leaving the folder or the view ends it.

use super::{PREFS, VideoWall};
use crate::model::{TILE_SIZES, VideoKey, VideoPrefs};
use crate::paint::video_in;
use crate::player::{PlayMsg, Start};
use crate::preview::VideoMsg;
use filemar_core::keys::Key;
use filemar_core::zoom::{ZoomChange, ZoomLevel};
use filemar_fs::listing::{ItemIx, Row};
use filemar_ui_base::geom::{Rect, V2};
use filemar_ui_base::keys::Pressed;
use filemar_view::media_tiles::{self, ButtonSign, TileWidth};
use filemar_view::rows::Click;
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_host::{FrameSize, VideoPosition};
use filemar_view::view_link::ViewMsg;
use filemar_view::view_mouse::{PressTo, RowsMove, ViewMouse};
use filemar_view::view_roles::{
    FrameInfo, ItemTargets, KeyUse, ListChange, RenameAt, ViewCommands, ViewDrop, ViewKeys, ViewLife, ViewPaint,
    ViewQueries, ViewRename,
};
use gpui::Window;
use gpui::{
    App, Bounds, Hitbox, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, ScrollEvent,
};

impl ViewPaint for VideoWall {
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

impl ViewMouse for VideoWall {
    fn press_to(&mut self, vcx: &mut ViewMut<'_>, e: &MouseDownEvent, _: &mut App) -> PressTo {
        if e.button == MouseButton::Left {
            match Click::of(e.click_count) {
                // A press on a tile's button is the button's alone: it neither selects nor opens nor drags the item.
                Click::Single => {
                    if let Some(key) = self.button_under(vcx, V2::from_point(e.position)) {
                        self.pressed = Some(key);
                        return PressTo::Taken;
                    }
                }
                // A double click opens the video in its program, also on the button, which the first click may have
                // brought up under the pointer: the tile does not play beside that.
                Click::Double => self.player.stop(),
            }
        }
        PressTo::Rows
    }

    fn captures(&self, button: MouseButton) -> bool {
        button == MouseButton::Left
    }

    /// Hover over the tiles (over a video the pointer's place chooses the still shown), or a drag (the rubber band, the scroll bar) that goes on outside the list.
    fn mouse_move(&mut self, vcx: &mut ViewMut<'_>, e: &MouseMoveEvent, over: bool, _: &mut App) -> Option<RowsMove> {
        if self.preview.follows_pointer() {
            vcx.notify();
        }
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
        if let Some(pressed) = self.pressed.take() {
            if self.button_under(vcx, at).is_some_and(|key| key == pressed) {
                self.button_clicked(vcx);
            }
            return false;
        }
        let plain_click = e.click_count == 1 && !e.modifiers.modified();
        if plain_click && let Some(row) = vcx.core.pointer().pressed {
            self.clicked(vcx, row, at);
        }
        true
    }

    fn wheel(&mut self, _: &mut ViewMut<'_>, _: &ScrollEvent, _: &mut App) -> bool {
        true
    }
}

impl VideoWall {
    /// The tile of `row` in the window.
    fn tile_of(vcx: &ViewMut<'_>, row: Row) -> Rect {
        let viewport = vcx.core.viewport();
        viewport.layout().item_rect(row).translate(viewport.origin())
    }

    /// The video whose button is at window point `p`: the button of the hovered tile, which only the tile of the
    /// video in the player has (playing or paused).
    fn button_under(&self, vcx: &ViewMut<'_>, p: V2) -> Option<VideoKey> {
        let row = vcx.core.pointer().hovered?;
        let key = video_in(vcx, row).filter(|key| self.player.plays(key))?;
        media_tiles::button_hit(Self::tile_of(vcx, row), p).then_some(key)
    }

    /// A click on the button of the video in the player: it pauses or goes on.
    fn button_clicked(&mut self, vcx: &mut ViewMut<'_>) {
        match self.player.sign() {
            Some(ButtonSign::Pause) => self.player.pause(),
            Some(ButtonSign::Play) => self.player.resume(),
            None => {}
        }
        vcx.notify();
    }

    /// Plays video `key` from its start in its tile in `row`, in place of the one that plays.
    fn play(&mut self, vcx: &mut ViewMut<'_>, key: VideoKey, row: Row) {
        let shown = vcx.core.shown().view();
        let Some(item) = row.item(shown) else { return };
        let Some(decoder) = self.preview.decoder(&self.prefs) else { return };
        let tile = Self::tile_of(vcx, row);
        let scale = self.scale.max(1.0);
        let pixels = |points: f32| (points * scale).ceil().max(1.0) as u32;
        let Some(tile) = FrameSize::new(pixels(tile.width()), pixels(tile.height())) else { return };
        let start =
            Start { facts: self.preview.facts_of(&key), key, item: vcx.core.content().named_ref(item), decoder, tile };
        self.player.start(start, vcx.host().videos(), vcx.core.view_sender(crate::ID));
    }

    /// A plain click on the tile in `row`, released at `at`, beside what the list does with it (it selects the
    /// item). A video that is not in the player plays from its start, where playing in the tiles is switched on.
    /// In the tile of the video in the player a click on the progress line jumps to the place clicked; elsewhere
    /// it lets a paused video go on and leaves a running one alone, which only its button pauses.
    fn clicked(&mut self, vcx: &mut ViewMut<'_>, row: Row, at: V2) {
        let Some(key) = video_in(vcx, row) else { return };
        if !self.player.plays(&key) {
            if self.prefs.play {
                self.play(vcx, key, row);
                vcx.notify();
            }
            return;
        }
        let jump = media_tiles::progress_hit(Self::tile_of(vcx, row), at).zip(self.preview.facts_of(&key));
        if let Some((fraction, facts)) = jump {
            self.player.jump(VideoPosition::at_fraction(fraction, facts.duration));
        } else if self.player.sign() == Some(ButtonSign::Play) {
            self.player.resume();
        } else {
            return;
        }
        vcx.notify();
    }
}

impl ViewKeys for VideoWall {
    /// Esc ends the playing video; every other key is the list's.
    fn key_down(&mut self, vcx: &mut ViewMut<'_>, e: &KeyDownEvent, _: &mut Window, _: &mut App) -> KeyUse {
        let escape = Key::of(&e.keystroke) == Some(Key::Escape) && !e.keystroke.modifiers.modified();
        if escape && self.player.is_playing() {
            self.player.stop();
            vcx.notify();
            return KeyUse::Used;
        }
        KeyUse::ListKeys
    }
}

impl ViewDrop for VideoWall {}

impl VideoWall {
    /// The tile width after `change`: a step through the view's widths, or the width the view starts with;
    /// `None` where nothing changes.
    fn zoomed(&self, change: ZoomChange) -> Option<TileWidth> {
        TILE_SIZES.change(self.prefs.tile(), VideoPrefs::default().tile(), change)
    }
}

impl ViewCommands for VideoWall {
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
        Some(ZoomLevel::of(self.prefs.tile().as_points(), VideoPrefs::default().tile().as_points()))
    }
}

impl ViewLife for VideoWall {
    fn settings_changed(&mut self, vcx: &mut ViewMut<'_>, cx: &mut App) {
        self.prefs = PREFS.get(vcx.host().view_sections(cx));
        self.preview.ask_decoders(vcx);
        if !self.prefs.play {
            self.player.stop();
        }
    }

    fn receive(&mut self, vcx: &mut ViewMut<'_>, msg: ViewMsg, _: &mut App) {
        match msg.downcast::<VideoMsg>() {
            Ok(msg) => self.preview.take(vcx, *msg),
            Err(msg) => {
                if let Ok(msg) = msg.downcast::<PlayMsg>() {
                    self.player.take(*msg);
                    vcx.notify();
                }
            }
        }
    }

    fn on_change(&mut self, _: &mut ViewMut<'_>, change: &ListChange<'_>, _: &mut App) {
        match change {
            ListChange::Leaving(_) => {
                self.preview.folder_left();
                self.player.stop();
            }
            // The video goes on when the user comes back and clicks its button.
            ListChange::Hidden => self.player.pause(),
            ListChange::Applied(_) | ListChange::FoldersChanged(_) => {}
        }
    }

    fn leave(&mut self, _: &mut ViewMut<'_>, window: &mut Window) {
        self.preview.release(window);
        self.player.release(window);
    }
}

impl ViewQueries for VideoWall {}

impl ItemTargets for VideoWall {}

impl ViewRename for VideoWall {
    /// Along the lower edge of the item's tile, where the hovered tile shows its name.
    fn rename_at(&self, vcx: &ViewRead<'_>, item: ItemIx) -> RenameAt {
        media_tiles::rename_field(vcx, item)
    }
}

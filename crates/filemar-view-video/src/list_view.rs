//! The video view behind [`ListView`](filemar_view::view_roles::ListView). Its mouse is the list's own rows on
//! the tiles' grid: presses, moves, releases and the wheel are all handed on. Its keys are the list's too. Its own
//! are the zoom, which steps through the view's tile widths and keeps the chosen one in the view's section of the
//! settings, the place of the rename field on a tile, what the hover preview needs (its workers' answers, a
//! repaint for every move of the pointer over a video, and its end when the folder or the view is left) and
//! playback: a plain click on a video's tile plays it there, pauses it or jumps to the clicked place of its
//! progress line, Esc and a double click (which opens the video in its program) end it, and so does leaving the
//! folder or the view.

use super::{PREFS, VideoWall};
use crate::model::TILE_SIZES;
use crate::paint::video_in;
use crate::player::{PlayMsg, Start};
use crate::preview::VideoMsg;
use filemar_core::keys::Key;
use filemar_core::zoom::ZoomStep;
use filemar_fs::listing::{ItemIx, Row, row_of};
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::keys::Pressed;
use filemar_ui_base::theme::metrics as m;
use filemar_view::media_tiles;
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
    App, Bounds, Hitbox, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
    ScrollWheelEvent,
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
    fn press_to(&mut self, _: &mut ViewMut<'_>, e: &MouseDownEvent, _: &mut App) -> PressTo {
        // A double click opens the video in its program: the tile does not play beside that.
        if e.button == MouseButton::Left && e.click_count >= 2 {
            self.player.stop();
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

impl VideoWall {
    /// A plain click on the tile in `row`, released at `at`: the playing video's tile pauses it, lets it go on or,
    /// on its progress line, jumps to the place clicked; another video's tile plays that video; any other tile
    /// ends the playing one.
    fn clicked(&mut self, vcx: &mut ViewMut<'_>, row: Row, at: V2) {
        if !self.prefs.play {
            return;
        }
        let Some(key) = video_in(vcx, row) else {
            self.player.stop();
            vcx.notify();
            return;
        };
        let viewport = vcx.core.viewport();
        let tile = viewport.layout().item_rect(row).translate(viewport.origin());
        if self.player.plays(&key) {
            match media_tiles::progress_hit(tile, at).zip(self.preview.facts_of(&key)) {
                Some((fraction, facts)) => self.player.jump(VideoPosition::at_fraction(fraction, facts.duration)),
                None => self.player.toggle_pause(),
            }
        } else if let Some(item) = row.item(vcx.core.shown().view())
            && let Some(decoder) = self.preview.decoder(&self.prefs)
        {
            let scale = self.scale.max(1.0);
            let pixels = |points: f32| (points * scale).ceil().max(1.0) as u32;
            let Some(tile) = FrameSize::new(pixels(tile.width()), pixels(tile.height())) else { return };
            let start = Start {
                facts: self.preview.facts_of(&key),
                key,
                item: vcx.core.content().named_ref(item),
                decoder,
                tile,
            };
            self.player.start(start, vcx.host().videos(), vcx.core.view_sender(crate::ID));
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

impl ViewCommands for VideoWall {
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
        let Some(row) = row_of(vcx.core.shown().view(), item) else { return RenameAt::Hidden };
        let viewport = vcx.core.viewport();
        let tile = viewport.layout().item_rect(row).translate(viewport.origin());
        let height = m::LIST_ROW_HEIGHT - 4.0;
        let field = Rect::from_min_max(
            v2(tile.left() + m::CELL_PAD, tile.bottom() - m::CELL_PAD - height),
            v2(tile.right() - m::CELL_PAD, tile.bottom() - m::CELL_PAD),
        );
        RenameAt::At(field)
    }
}

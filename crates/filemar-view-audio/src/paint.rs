//! One frame of the audio view: the tiles' grid for the list's width and the chosen tile width, then every tile in
//! view (a track's cover cropped to the tile or, where it has none, a drawn tile with its title; else a plain tile
//! with icon and name; over the hovered tile its title, artist and length and the button with the play sign; in
//! the tile in the player the button with the pause sign, or the play sign while paused; along the lower edge of
//! the tile in the player and of the tile the pointer rests on the track's waveform, bright as far as the track
//! has played; the
//! selection, focus and drop marks), the rubber band, the empty folder's message and the scroll bar. While a
//! track plays in a tile in view, the list repaints by itself to move the waveform's progress. A track the
//! player could not play is told here.

use super::{AudioWall, Started};
use crate::model::{Hue, Tile, TrackKey, facts_text};
use crate::theme as ts;
use crate::tracks::{Look, Tracks};
use crate::waves::{WaveFor, Waves};
use filemar_audio::waveform::Waveform;
use filemar_fs::listing::Row;
use filemar_i18n::{t, tf};
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::notice::{self, Notice};
use filemar_ui_base::text::{Painter, Size, faded};
use filemar_ui_base::theme::metrics as m;
use filemar_view::media_tiles::{self, Marks, Pointer, TileShape};
use filemar_view::paint::{IconCtx, ItemState};
use filemar_view::rows::{Frame, RowsCx};
use filemar_view::view_cx::ViewMut;
use filemar_view::view_host::{AudioError, Failure, NowPlaying, Phase, ThumbStamp, with_icons};
use gpui::{App, Bounds, Hitbox, Pixels, Window};
use std::time::Duration;

/// How often the list repaints while a track plays in a tile in view.
const PLAYING_REPAINT: Duration = Duration::from_millis(100);

impl AudioWall {
    pub(crate) fn paint_frame(
        &mut self,
        vcx: &mut ViewMut<'_>,
        bounds: Bounds<Pixels>,
        hitbox: Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        let area = Rect::from_bounds(bounds);
        let pointer = Pointer { at: V2::from_point(window.mouse_position()), over: hitbox.is_hovered(window) };
        let layout = media_tiles::tile_grid(area.width(), self.prefs.tile(), TileShape::SQUARE);
        let frame = media_tiles::lay_out(vcx, area, layout, pointer);
        let pictures = vcx.host().prefs(cx).thumbnails.shown();
        let now = filemar_ui_base::anim::now();
        let audio = vcx.host().audio();
        if let Some(failure) = audio.take_failure() {
            tell(&failure);
        }
        let state = audio.state();
        let playing = state.active();
        if playing.is_none_or(|now| Some(now.track()) != self.started.as_ref().map(Started::track)) {
            // The track this view started has ended, or another one took its place.
            self.started = None;
        }
        let hovered = vcx.core.pointer().hovered.and_then(|row| track_in(vcx, row));
        let rested = self.waves.rested(vcx, hovered.as_ref(), now);
        let (scale, list) = (window.scale_factor(), vcx.core.list_id());
        let (tracks, waves) = (&mut self.tracks, &mut self.waves);
        let playing_shown = with_icons(vcx.host(), cx, |icons, cx| {
            vcx.core.icon_generation(icons);
            icons.drop_evicted(window, cx);
            let mut pt = Painter::new(window, cx);
            // The icons of plain tiles are never thumbnails.
            let mut ic = IconCtx { icons, scale, thumbnails: false, palette: vcx.core.palette() };
            let playing_shown = pt.clipped(area, |pt| {
                let scene = Scene { pictures, playing, rested };
                let playing_shown = paint_tiles(vcx, pt, &mut ic, &frame, tracks, waves, scene);
                let mut rows = RowsCx::of_view(vcx, &mut self.header);
                rows.paint_band(pt, &frame);
                rows.empty_message(pt, area);
                rows.paint_scroll_bar(pt, pointer.at);
                playing_shown
            });
            if ic.icons.take_missed() {
                ic.icons.wait(list);
            }
            playing_shown
        });
        self.tracks.end_paint(vcx, window);
        if playing_shown && playing.is_some_and(|now| now.phase() != Phase::Paused) {
            vcx.repaint_after(PLAYING_REPAINT);
        }
        if vcx.core.band_autoscroll() {
            filemar_ui_base::anim::request_frame(window, cx);
        }
    }
}

/// Tells the user of a track the player could not play.
fn tell(failure: &Failure) {
    let name = failure.track.file_name().map(|name| name.to_string_lossy()).unwrap_or_default();
    match &failure.error {
        AudioError::NoDevice => notice::post(Notice::info(t("audio.no_device"))),
        AudioError::Unsupported => notice::post(Notice::info(tf!("audio.unsupported", name))),
        AudioError::Io(why) => notice::error(tf!("audio.cannot_read", name, why)),
    }
}

/// The track shown in `row`: a file on this computer whose content is here.
pub(crate) fn track_in(vcx: &ViewMut<'_>, row: Row) -> Option<TrackKey> {
    let item = row.item(vcx.core.shown().view())?;
    let it = vcx.core.listing().item(item);
    if it.is_cloud_only() || Tile::of(&vcx.core.listing().file_type(item)) != Tile::Track {
        return None;
    }
    Some(TrackKey { path: vcx.local_item(item)?.path(), stamp: ThumbStamp::of(it) })
}

/// The band along the lower edge of `tile` that holds the waveform.
pub(crate) fn wave_band(tile: Rect) -> Rect {
    let height = ts::WAVE_BAND.min(tile.height() * ts::WAVE_BAND_MOST);
    Rect::from_min_max(v2(tile.left(), tile.bottom() - height), tile.max)
}

/// The place a click at `p` into the waveform of `tile` means, from 0 (the start) to 1 (the end); `None` for a
/// click elsewhere.
pub(crate) fn wave_hit(tile: Rect, p: V2) -> Option<f32> {
    (wave_band(tile).contains(p) && tile.width() > 0.0).then(|| ((p.x - tile.left()) / tile.width()).clamp(0.0, 1.0))
}

/// What a click on a tile's button does, which is the sign it shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ButtonSign {
    /// Plays the track, or lets it go on.
    Play,
    /// Holds the playing track.
    Pause,
}

impl ButtonSign {
    /// The sign of the button of the tile in the player, its track in `phase`.
    pub(crate) fn in_player(phase: Phase) -> ButtonSign {
        match phase {
            Phase::Starting | Phase::Playing => ButtonSign::Pause,
            Phase::Paused => ButtonSign::Play,
        }
    }
}

/// The middle and the radius of the round button of `tile`.
fn button(tile: Rect) -> (V2, f32) {
    (tile.center(), (tile.width() * ts::BUTTON_PART).clamp(ts::BUTTON_LEAST, ts::BUTTON_MOST))
}

/// Whether window point `p` is on the button of `tile`.
pub(crate) fn button_hit(tile: Rect, p: V2) -> bool {
    let (center, radius) = button(tile);
    let (dx, dy) = (p.x - center.x, p.y - center.y);
    dx * dx + dy * dy <= radius * radius
}

/// What one paint knows beside the tiles.
#[derive(Clone, Copy)]
struct Scene<'a> {
    /// Whether covers are shown as pictures (else every track's tile is drawn).
    pictures: bool,
    /// The track in the player.
    playing: Option<&'a NowPlaying>,
    /// Whether the pointer has rested on the hovered tile.
    rested: bool,
}

/// Paints the tiles in view; returns whether the tile of the track in the player is among them.
fn paint_tiles(
    vcx: &mut ViewMut<'_>,
    pt: &mut Painter,
    ic: &mut IconCtx,
    frame: &Frame,
    tracks: &mut Tracks,
    waves: &mut Waves,
    scene: Scene<'_>,
) -> bool {
    let n = vcx.core.shown().view().len();
    let mut playing_shown = false;
    for row in frame.layout.visible(frame.viewport, n) {
        let item = vcx.core.shown().view()[row];
        let rect = frame.screen_rect(frame.layout.item_rect(row));
        if !rect.intersects(frame.clip) {
            continue;
        }
        // Whole points, so two tiles leave no seam between them where their shared edge falls between two pixels.
        let tile = Rect::from_min_max(
            v2(rect.left().floor(), rect.top().floor()),
            v2(rect.right().ceil(), rect.bottom().ceil()),
        );
        let st = ItemState::of(&*vcx.core, item, row);
        let it = *vcx.core.listing().item(item);
        let key = track_in(vcx, row);
        let playing = key.as_ref().and_then(|key| scene.playing.filter(|now| *now.track() == key.path));
        playing_shown |= playing.is_some();
        pt.clipped(tile, |pt| {
            pt.rect(tile, 0.0, media_tiles::TILE);
            match &key {
                None => media_tiles::plain_tile(vcx, pt, ic, tile, item, &it, st),
                Some(key) => {
                    let (name, fade) = (vcx.display_name(item), vcx.fade(item, &it));
                    let look = tracks.look(key, scene.pictures);
                    let info = look.info();
                    let title = info.and_then(|info| info.tags.title.as_deref()).unwrap_or(name);
                    let artist = info.and_then(|info| info.tags.artist.as_deref());
                    let length = info.and_then(|info| info.tags.length);
                    match look {
                        Look::Unread => {}
                        Look::Cover(_, picture) => media_tiles::picture(pt, tile, picture, fade),
                        Look::Drawn(info) => {
                            let hue = Hue::of_album(info.tags.album.as_deref().unwrap_or(title));
                            paint_drawn(pt, tile, hue, title, artist, fade);
                        }
                    }
                    // The waveform of the track in the player, and of the one the pointer rests on.
                    let wave = match (playing.is_some(), st.hovered && scene.rested) {
                        (true, _) => waves.get(vcx, key, WaveFor::Player),
                        (false, true) => waves.get(vcx, key, WaveFor::Pointer),
                        (false, false) => None,
                    };
                    let band = wave_band(tile);
                    if st.hovered {
                        pt.rect(band, 0.0, faded(ts::BLACK, ts::WAVE_SHADE));
                        let above = Rect::from_min_max(tile.min, v2(tile.right(), band.top()));
                        media_tiles::hover_row(pt, above, title, &facts_text(artist, length));
                    } else if playing.is_some() {
                        let fade_in = Rect::from_min_max(v2(band.left(), band.top() - ts::WAVE_FADE), band.max);
                        pt.gradient(fade_in, 180.0, faded(ts::BLACK, 0.0), faded(ts::BLACK, ts::WAVE_SHADE));
                    }
                    // How far the track in the player is, once its length is known.
                    let progress = playing
                        .map(|now| now.length().or(length).map_or(0.0, |length| now.position().fraction_of(length)));
                    match (&wave, progress) {
                        (Some(wave), _) => paint_wave(pt, band, wave, progress),
                        (None, Some(progress)) => media_tiles::progress_line(pt, tile, progress),
                        (None, None) => {}
                    }
                    // The button: always in the tile in the player, else while the pointer is over the tile.
                    match playing {
                        Some(now) => paint_button(pt, tile, ButtonSign::in_player(now.phase())),
                        None if st.hovered => paint_button(pt, tile, ButtonSign::Play),
                        None => {}
                    }
                }
            }
            let marks = if playing.is_some() { Marks::FrameOnly } else { Marks::Tinted };
            media_tiles::state_marks(pt, tile, st, ic.palette, marks);
        });
    }
    playing_shown
}

/// A tile drawn in place of a cover: `title` and, below it, `artist`, both centered on a color of `hue`, at
/// opacity `fade`.
fn paint_drawn(pt: &mut Painter, tile: Rect, hue: Hue, title: &str, artist: Option<&str>, fade: f32) {
    let (top, bottom) = ts::drawn_cover(hue);
    pt.gradient(tile, 180.0, top, bottom);
    let room = (tile.width() - 2.0 * m::CELL_PAD).max(0.0);
    let (title_h, artist_h) = (pt.line_height(Size::Body), pt.line_height(Size::Small));
    let (title, _) = pt.name_line(title, ts::DRAWN_TITLE, room);
    let artist = artist.map(|artist| pt.name_line_in(artist, Size::Small, ts::DRAWN_ARTIST, room).0);
    let height = title_h + artist.as_ref().map_or(0.0, |_| ts::DRAWN_GAP + artist_h);
    let top = tile.center().y - height / 2.0;
    pt.line(&title, tile.center().x - f32::from(title.width()) / 2.0, top + title_h / 2.0, Size::Body);
    if let Some(artist) = artist {
        let y = top + title_h + ts::DRAWN_GAP + artist_h / 2.0;
        pt.line(&artist, tile.center().x - f32::from(artist.width()) / 2.0, y, Size::Small);
    }
    if fade < 1.0 {
        // Blend towards the tile below, as a faded picture does.
        pt.rect(tile, 0.0, faded(media_tiles::TILE, 1.0 - fade));
    }
}

/// Paints `wave` as bars across `band`, each as high as its part of the track is loud; with a `progress` (from 0
/// to 1) the bars up to it are bright, the others dim.
fn paint_wave(pt: &mut Painter, band: Rect, wave: &Waveform, progress: Option<f32>) {
    let step = ts::WAVE_BAR + ts::WAVE_GAP;
    let count = (band.width() / step).floor() as usize;
    if count == 0 {
        return;
    }
    let most = (band.height() - 2.0 * ts::WAVE_PAD).max(ts::WAVE_LEAST);
    let reached = progress.map_or(0.0, |progress| progress.clamp(0.0, 1.0) * band.width());
    for (bar, level) in wave.bars(count).enumerate() {
        let x = bar as f32 * step;
        // The root lifts the quiet parts, which a straight scale would leave as flat as silence.
        let height = (level.sqrt() * most).max(ts::WAVE_LEAST);
        let color = if x < reached { ts::WHITE } else { ts::WAVE_AHEAD };
        let center = v2(band.left() + x + ts::WAVE_BAR / 2.0, band.center().y);
        pt.rect(Rect::from_center_size(center, v2(ts::WAVE_BAR, height)), 0.0, color);
    }
}

/// Paints the round button in the middle of `tile` with `sign`: a triangle to play, two bars to pause.
fn paint_button(pt: &mut Painter, tile: Rect, sign: ButtonSign) {
    let (center, radius) = button(tile);
    pt.circle_filled(center, radius, ts::BUTTON_DISC);
    let half = radius * 0.42;
    match sign {
        ButtonSign::Play => {
            // Shifted a little to the right, where a triangle's weight lies.
            let left = center.x - half * 0.7;
            let points = [v2(left, center.y - half), v2(left + half * 1.8, center.y), v2(left, center.y + half)];
            pt.polygon(&points, ts::WHITE);
        }
        ButtonSign::Pause => {
            let bar = v2(half * 0.6, half * 2.0);
            pt.rect(Rect::from_center_size(center - v2(half * 0.55, 0.0), bar), 0.0, ts::WHITE);
            pt.rect(Rect::from_center_size(center + v2(half * 0.55, 0.0), bar), 0.0, ts::WHITE);
        }
    }
}

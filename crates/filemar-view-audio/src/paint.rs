//! One frame of the audio view: the tiles' grid for the list's width and the chosen tile width, then every tile in
//! view (a track's cover cropped to the tile or, where it has none, a drawn tile with its title; else a plain tile
//! with icon and name; over the hovered tile its title, artist and length and the button with the play sign; in
//! the tile in the player the button with the pause sign, or the play sign while paused; along the lower edge of
//! the tile in the player the spectrum of what sounds just now above a progress line, or the track's waveform,
//! bright as far as the track has played, as the user chose; along that of another tile the pointer rests on its
//! track's waveform; the selection, focus and drop marks), the rubber band, the empty folder's message and the scroll bar. While a
//! track plays in a tile in view, the list repaints by itself to move the progress and, with every frame, the
//! spectrum's bars. A track the
//! player could not play is told here.

use super::{AudioWall, Started};
use crate::meter::{Bar, Meter};
use crate::model::{Hue, SoundPicture, Tile, TrackKey, facts_text};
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
use filemar_view::media_tiles::{self, ButtonSign, ItemTile, Marks, PictureFit, Pointer, TileShape};
use filemar_view::paint::{IconCtx, ItemState};
use filemar_view::rows::{Frame, RowsCx};
use filemar_view::scroll::IdleBar;
use filemar_view::view_cx::ViewMut;
use filemar_view::view_host::{Audio, AudioError, Failure, NowPlaying, Phase, ThumbStamp, with_icons};
use gpui::{App, Bounds, Hitbox, Pixels, Window};
use std::sync::Arc;
use std::time::Duration;

/// How often the list repaints while a track plays in a tile in view, unless the spectrum moves with every frame.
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
        let layout = media_tiles::tile_grid(
            vcx,
            filemar_view::scroll::beside_bars(area, 0.0, vcx.core.palette()).width(),
            self.prefs.tile(),
            TileShape::SQUARE,
        );
        let frame = media_tiles::lay_out(vcx, area, layout, pointer);
        let (pictures, motion) = {
            let prefs = vcx.host().prefs(cx);
            (prefs.thumbnails.shown(), prefs.motion)
        };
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
        let scale = window.scale_factor();
        let picture = self.prefs.picture;
        let sounds = Sounds { waves: &mut self.waves, meter: &mut self.meter };
        let tracks = &mut self.tracks;
        let playing_shown = with_icons(vcx.host(), cx, |icons, cx| {
            vcx.core.icon_generation(icons);
            icons.drop_evicted(window, cx);
            let mut pt = Painter::new(window, cx);
            // The icons of plain tiles are never thumbnails.
            let mut ic = IconCtx::new(icons, scale, false, vcx.core, &pt);
            let playing_shown = pt.clipped(area, |pt| {
                let scene = Scene { pictures, picture, playing, rested, now, sounding: audio };
                let playing_shown = paint_tiles(vcx, pt, &mut ic, &frame, tracks, sounds, scene);
                let mut rows = RowsCx::of_view(vcx, &mut self.header);
                rows.paint_group_heads(pt, &frame, &mut ic);
                rows.paint_band(pt, &frame);
                rows.empty_message(pt, area);
                rows.paint_scroll_bar(pt, pointer.at, IdleBar::Shown);
                playing_shown
            });
            filemar_view::paint::icons_painted(vcx.core, &mut pt, &mut ic);
            playing_shown
        });
        self.tracks.end_paint(vcx, window);
        let sounds = playing.is_some_and(|now| now.phase() != Phase::Paused);
        let moves = match picture {
            // The bars of a paused track still sink to the bottom.
            SoundPicture::Spectrum => sounds || self.meter.is_up(),
            SoundPicture::Waveform => sounds,
        };
        if playing_shown && moves {
            if picture == SoundPicture::Spectrum && !motion.transitions_off() {
                filemar_ui_base::anim::request_frame(window, cx);
            } else {
                vcx.repaint_after(PLAYING_REPAINT);
            }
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

/// The band along the lower edge of `tile` that holds the waveform or the spectrum.
pub(crate) fn wave_band(tile: Rect) -> Rect {
    let height = ts::WAVE_BAND.min(tile.height() * ts::WAVE_BAND_MOST);
    Rect::from_min_max(v2(tile.left(), tile.bottom() - height), tile.max)
}

/// The place a click at `p` into the waveform or the spectrum of `tile` means, from 0 (the start) to 1 (the end); `None` for a
/// click elsewhere.
pub(crate) fn wave_hit(tile: Rect, p: V2) -> Option<f32> {
    (wave_band(tile).contains(p) && tile.width() > 0.0).then(|| ((p.x - tile.left()) / tile.width()).clamp(0.0, 1.0))
}

/// The sign of the button of the tile in the player, its track in `phase`.
pub(crate) fn button_sign(phase: Phase) -> ButtonSign {
    match phase {
        Phase::Starting | Phase::Playing => ButtonSign::Pause,
        Phase::Paused => ButtonSign::Play,
    }
}

/// What one paint knows beside the tiles.
#[derive(Clone, Copy)]
struct Scene<'a> {
    /// Whether covers are shown as pictures (else every track's tile is drawn).
    pictures: bool,
    /// What the tile of the track in the player shows of its sound.
    picture: SoundPicture,
    /// The track in the player.
    playing: Option<&'a NowPlaying>,
    /// Whether the pointer has rested on the hovered tile.
    rested: bool,
    /// The time of the paint, on the animation clock.
    now: f64,
    /// The player, asked for what sounds.
    sounding: &'static dyn Audio,
}

/// What the tiles show of the tracks' sound.
struct Sounds<'a> {
    waves: &'a mut Waves,
    meter: &'a mut Meter,
}

/// What a tile shows of its track's sound.
enum Shown<'a> {
    Nothing,
    Wave(Arc<Waveform>),
    Spectrum(&'a [Bar]),
}

/// Paints the tiles in view; returns whether the tile of the track in the player is among them.
fn paint_tiles(
    vcx: &mut ViewMut<'_>,
    pt: &mut Painter,
    ic: &mut IconCtx,
    frame: &Frame,
    tracks: &mut Tracks,
    sounds: Sounds<'_>,
    scene: Scene<'_>,
) -> bool {
    let Sounds { waves, meter } = sounds;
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
                None => media_tiles::plain_tile(vcx, pt, ic, ItemTile { rect: tile, item, it: &it, state: st }),
                Some(key) => {
                    let (name, fade) = (vcx.display_name(item), vcx.fade(item, &it));
                    let look = tracks.look(key, scene.pictures);
                    let info = look.info();
                    let title = info.and_then(|info| info.tags.title.as_deref()).unwrap_or(name);
                    let artist = info.and_then(|info| info.tags.artist.as_deref());
                    let length = info.and_then(|info| info.tags.length);
                    match look {
                        Look::Unread => ic.awaits(),
                        Look::Cover(_, arrived, picture) => {
                            let visible = ic.arriving(arrived) * fade;
                            media_tiles::picture(pt, tile, picture, PictureFit::Cover, visible);
                        }
                        Look::Drawn(info, arrived) => {
                            let visible = ic.arriving(arrived) * fade;
                            let hue = Hue::of_album(info.tags.album.as_deref().unwrap_or(title));
                            pt.faded(visible, |pt| paint_drawn(pt, tile, hue, title, artist));
                        }
                    }
                    let band = wave_band(tile);
                    let wave = |wave: Option<Arc<Waveform>>| wave.map_or(Shown::Nothing, Shown::Wave);
                    let shown = match (playing.is_some(), scene.picture) {
                        (true, SoundPicture::Spectrum) => {
                            let spectrum = scene.sounding.sounding().spectrum(spectrum_bars(band));
                            Shown::Spectrum(meter.follow(&spectrum, scene.now))
                        }
                        (true, SoundPicture::Waveform) => wave(waves.get(vcx, key, WaveFor::Player)),
                        // A track that does not sound has no spectrum: the pointer shows its waveform.
                        (false, _) if st.hovered && scene.rested => wave(waves.get(vcx, key, WaveFor::Pointer)),
                        (false, _) => Shown::Nothing,
                    };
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
                    match shown {
                        Shown::Wave(wave) => paint_wave(pt, band, &wave, progress),
                        Shown::Spectrum(bars) => {
                            paint_spectrum(pt, band, bars);
                            media_tiles::progress_line(pt, tile, progress.unwrap_or(0.0));
                        }
                        Shown::Nothing => {
                            if let Some(progress) = progress {
                                media_tiles::progress_line(pt, tile, progress);
                            }
                        }
                    }
                    // The button, only in the tile of the track in the player: pause while it plays, play while it
                    // is paused.
                    if let Some(now) = playing {
                        media_tiles::play_button(pt, tile, button_sign(now.phase()));
                    }
                    media_tiles::picture_marks(vcx, pt, tile, item);
                }
            }
            let marks = if playing.is_some() { Marks::FrameOnly } else { Marks::Tinted };
            media_tiles::state_marks(pt, tile, st, ic.palette, marks);
        });
    }
    playing_shown
}

/// A tile drawn in place of a cover: `title` and, below it, `artist`, both centered on a color of `hue`.
fn paint_drawn(pt: &mut Painter, tile: Rect, hue: Hue, title: &str, artist: Option<&str>) {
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

/// The bars of the spectrum that fit into `band`.
fn spectrum_bars(band: Rect) -> usize {
    (band.width() / (ts::SPECTRUM_BAR + ts::SPECTRUM_GAP)).floor() as usize
}

/// Paints the spectrum's `bars` standing in `band`, from the low notes on the left to the high ones on the right,
/// each with its cap above it.
fn paint_spectrum(pt: &mut Painter, band: Rect, bars: &[Bar]) {
    let step = ts::SPECTRUM_BAR + ts::SPECTRUM_GAP;
    let most = (band.height() - 2.0 * ts::WAVE_PAD).max(0.0);
    let floor = band.bottom() - ts::WAVE_PAD;
    // The bars stand in the middle: what is left beside them is less than one bar.
    let left = band.left() + (band.width() - bars.len() as f32 * step + ts::SPECTRUM_GAP) / 2.0;
    for (ix, bar) in bars.iter().enumerate() {
        let x = left + ix as f32 * step;
        let column = |top: f32, bottom: f32| Rect::from_min_max(v2(x, top), v2(x + ts::SPECTRUM_BAR, bottom));
        if bar.level > 0.0 {
            pt.rect(column(floor - bar.level * most, floor), 0.0, ts::SPECTRUM);
        }
        if bar.cap > 0.0 {
            let top = floor - bar.cap * most;
            pt.rect(column(top - ts::SPECTRUM_CAP, top), 0.0, ts::WHITE);
        }
    }
}

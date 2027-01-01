//! The audio view (`MODE`, its UI-free [`model`]): a folder as a wall of square tiles without borders or gaps, as
//! many in a line as the list's width holds. A track's tile is filled by its cover: the picture in the file, else
//! the folder's `cover.jpg` or `folder.jpg`, else a drawn tile with the title on a color made from the album's
//! name ([`tracks`]); folders and other files are plain dark tiles with icon and name. A tile shows no text until
//! the pointer is over it: then its title, artist and length stand on a dark fade above its lower edge. A plain
//! click on a track's tile selects it, as in every view, and plays the track from its start through the
//! program's one player. Only the tile of the track in the player has a round button in its middle: the pause
//! sign while it plays, the play sign while it is paused; a click on it pauses the track or lets it go on, and so
//! does a click on the paused tile beside it. A double click opens the item in its program, as in every view, also
//! on the button, and takes back what its first click did to the player ([`ByClick`]). Esc ends the track, and so
//! does leaving the folder or the view or closing the tab ([`Started`]);
//! showing another tab pauses it, scrolling changes nothing. The tile of the track in
//! the player shows along its lower edge the spectrum of what sounds just now ([`meter`]) above a progress line, or,
//! as the user chooses, the track's waveform as its progress line; a click there jumps to that place in the track.
//! Another track's tile the pointer rests on shows its waveform ([`waves`]). Nothing sounds on hovering. The
//! view scans nothing: items, order and selection are the list's, and its tiles are the list's own grid
//! (`filemar_view::media_tiles`), so selecting, the rubber band, dragging, dropping, the keyboard and scrolling
//! work as in the icon views. Zooming steps through the view's own tile widths, kept in its section of the
//! settings. [`paint`] paints a frame, [`list_view`] is the view's interface, [`settings`] its rows on the
//! settings pages, [`theme`] its sizes and colors.

mod list_view;
mod meter;
mod model;
mod paint;
mod settings;
mod theme;
mod tracks;
mod waves;

use crate::meter::Meter;
use crate::model::{AudioPrefs, TrackKey, VolumeWheel};
use crate::tracks::Tracks;
use crate::waves::Waves;
use filemar_core::settings::{ModeId, ViewId};
use filemar_core::view_sections::Section;
use filemar_fs::path::LocalPath;
use filemar_ui_base::pen::Pen;
use filemar_view::registry::{DeepUse, FolderChange, ModeIcon, ModeSpec, ViewSpec, empty_of, make_of};
use filemar_view::rows::Header;
use filemar_view::view_host::Audio;
use filemar_view::view_submenu::SubmenuPart;
use std::sync::Arc;

/// The view's id, the name of its section of the settings.
pub(crate) const ID: ViewId = ViewId::new("audio");

/// The view's mode.
pub(crate) const MODE: ModeId = ModeId::new("Music");

/// The view's section of the settings.
pub(crate) const PREFS: Section<AudioPrefs> = Section::new(ID);

/// Two beamed notes.
fn icon(p: &mut Pen<'_>) {
    p.fill_circle(-3.6, 5.0, 2.0);
    p.fill_circle(3.4, 3.5, 2.0);
    p.line((-1.7, 5.0), (-1.7, -5.0));
    p.line((5.3, 3.5), (5.3, -6.5));
    p.thick_line((-1.7, -5.0), (5.3, -6.5), 2.2);
}

/// The view's registration.
pub const SPEC: ViewSpec = ViewSpec {
    id: ID,
    modes: &[ModeSpec {
        mode: MODE,
        label: filemar_i18n::tr_mark!("cmd.music"),
        icon: ModeIcon(icon),
        submenu: Some(filemar_view::view_submenu::ViewSubmenu::MediaViews),
        part: SubmenuPart::First,
    }],
    commands: list_view::COMMANDS,
    make: make_of::<AudioWall>,
    empty: empty_of::<AudioWall>,
    folder_look: false,
    stays_on_browse: false,
    folder_change: FolderChange::TurnsPage,
    marks_type_ahead: false,
    filter_marks: &[],
    deep: DeepUse::Drops,
    groups: filemar_view::registry::GroupUse::Shows,
    settings: Some(settings::SETTINGS),
    forget_widths: None,
};

/// The view's state in one list.
#[derive(Default)]
pub(crate) struct AudioWall {
    /// The view's section of the settings as it was when the view last heard of them.
    prefs: Arc<AudioPrefs>,
    /// The list's rows component paints its rubber band and scroll bar under a header; the wall shows none.
    header: Header,
    /// The tags and covers of the tracks shown.
    tracks: Tracks,
    /// The waveforms of the track in the player and of the hovered one.
    waves: Waves,
    /// The spectrum's bars of the track in the player.
    meter: Meter,
    /// The track this view put into the player.
    started: Option<Started>,
    /// The track whose button the pointer went down on and has not come up from yet.
    pressed: Option<TrackKey>,
    /// What the last click on a tile did to the player, for the double click it may turn out to begin.
    by_click: Option<ByClick>,
    /// The wheel's turning over the button of the track in the player, on its way to a step of the loudness.
    volume_wheel: VolumeWheel,
}

/// What a plain click on a tile did to the player. A double click opens the item in its program, so it takes back
/// what its first click did: a track that click started ends, one it let go on pauses again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ByClick {
    Started,
    Resumed,
}

/// A track a view put into the player. Dropping it (the view or its folder is left, the tab is closed) ends the
/// track, unless another one has taken its place in the player by then.
pub(crate) struct Started {
    track: LocalPath,
    audio: &'static dyn Audio,
}

impl Started {
    /// Plays `track` from its start.
    pub(crate) fn play(track: LocalPath, audio: &'static dyn Audio) -> Started {
        audio.play(track.clone());
        Started { track, audio }
    }

    pub(crate) fn track(&self) -> &LocalPath {
        &self.track
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        if self.audio.state().active().is_some_and(|now| *now.track() == self.track) {
            self.audio.stop();
        }
    }
}

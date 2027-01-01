//! The video view (`MODE`, its UI-free [`model`]): a folder as a wall of large 16:9 tiles without borders or gaps,
//! as many in a line as the list's width holds. A video's tile is filled by its thumbnail, cropped to the tile,
//! and so is a picture's, which has neither preview nor playing;
//! folders and other files are plain dark tiles with icon and name. A tile shows no text until the pointer is over
//! it: then its name, length and picture size stand on a dark fade along its lower edge, and once the pointer
//! rests there the tile shows stills of the video, chosen by where the pointer is across the tile ([`preview`]).
//! A plain click on a video's tile selects it, as in every view, and plays the video there, without sound. Only
//! the tile of the video in the player has a round button in its middle: the pause sign while the pointer is over
//! the running video, the play sign of a paused one; a click on it pauses the video or lets it go on, and so does
//! a click on the paused tile beside it. A double click opens the video in its program, as in every view, also on
//! the button, and ends it in its tile.
//! A click on the line along the playing tile's lower edge jumps to that place, Esc ends the video, and so does
//! leaving the folder or scrolling the tile out of view; the list's tab giving way to another one pauses it
//! ([`player`]). The view scans nothing: items, order and selection
//! are the list's, and its tiles are the list's own grid (`filemar_view::media_tiles`), so selecting, the rubber
//! band, dragging, dropping, the keyboard and scrolling work as in the icon views. Zooming steps through the
//! view's own tile widths, kept in its section of the settings. [`paint`] paints a frame, [`list_view`] is the
//! view's interface, [`settings`] its rows on the settings pages, [`theme`] its sizes.

mod list_view;
mod model;
mod paint;
mod player;
mod preview;
mod settings;
mod theme;

use crate::model::{VideoKey, VideoPrefs};
use crate::player::Player;
use crate::preview::Preview;
use filemar_core::settings::{ModeId, ViewId};
use filemar_core::view_sections::Section;
use filemar_ui_base::pen::Pen;
use filemar_view::registry::{DeepUse, FolderChange, ModeIcon, ModeSpec, ViewSpec, empty_of, make_of};
use filemar_view::rows::Header;
use filemar_view::view_submenu::SubmenuPart;
use std::sync::Arc;

/// The view's id, the name of its section of the settings.
pub(crate) const ID: ViewId = ViewId::new("video");

/// The view's mode.
pub(crate) const MODE: ModeId = ModeId::new("Videos");

/// The view's section of the settings.
pub(crate) const PREFS: Section<VideoPrefs> = Section::new(ID);

/// A screen with a play sign.
fn icon(p: &mut Pen<'_>) {
    p.rect(0.0, 0.0, 15.0, 11.0);
    p.fill(&[(-2.0, -3.0), (3.0, 0.0), (-2.0, 3.0)]);
}

/// The view's registration.
pub const SPEC: ViewSpec = ViewSpec {
    id: ID,
    modes: &[ModeSpec {
        mode: MODE,
        label: filemar_i18n::tr_mark!("cmd.videos"),
        icon: ModeIcon(icon),
        submenu: Some(filemar_view::view_submenu::ViewSubmenu::MediaViews),
        part: SubmenuPart::First,
    }],
    commands: &[],
    make: make_of::<VideoWall>,
    empty: empty_of::<VideoWall>,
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
pub(crate) struct VideoWall {
    /// The view's section of the settings as it was when the view last heard of them.
    prefs: Arc<VideoPrefs>,
    /// The list's rows component paints its rubber band and scroll bar under a header; the wall shows none.
    header: Header,
    /// The hover preview: the hovered video's facts and stills.
    preview: Preview,
    /// The video that plays in its tile.
    player: Player,
    /// The video whose button the pointer went down on and has not come up from yet.
    pressed: Option<VideoKey>,
    /// The window's pixels per point in the last paint (0 before the first one).
    scale: f32,
}

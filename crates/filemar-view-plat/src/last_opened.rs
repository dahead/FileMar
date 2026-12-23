//! The file opened last in the shown folder, which carries a checkered flag: the newest of the recently opened files
//! filemar keeps that is still there. It is looked for again only when that list or the folder changed.

use super::render::{Canvas, fill};
use filemar_fs::listing::ItemIx;
use filemar_view::core::IndexStamp;
use filemar_view::view_cx::ViewRead;
use gpui::App;
use std::ffi::OsString;

/// The flag: its cloth and the squares on it (pixels), how far its pole rises over the symbol, and its colors.
const CLOTH_W: i32 = 10;
const CLOTH_H: i32 = 6;
const SQUARE: i32 = 2;
const RISE: i32 = 8;
const POLE: u32 = 0xFF2A2A30;
const LIGHT: u32 = 0xFFF8F8F4;
const DARK: u32 = 0xFF16181E;
/// How many times a second the cloth waves.
const WAVES: f32 = 3.0;

/// What the file was looked for in: the opened files of the folder, newest first, and the folder's content.
#[derive(PartialEq)]
struct SoughtIn {
    opened: Vec<OsString>,
    stamp: IndexStamp,
    content: u64,
}

/// The file opened last in the shown folder.
#[derive(Default)]
pub(crate) struct LastOpened {
    item: Option<ItemIx>,
    sought_in: Option<SoughtIn>,
}

impl LastOpened {
    pub(crate) fn item(&self) -> Option<ItemIx> {
        self.item
    }

    /// Follows the recently opened files and the folder.
    pub(crate) fn update(&mut self, vcx: &ViewRead<'_>, cx: &App) {
        let (host, folder) = (vcx.host(), vcx.core.place().and_then(|place| place.item_path()));
        let case = host.path_case();
        let here = folder.into_iter().flat_map(|folder| {
            let lies_here = move |parent| folder.same(&parent, case);
            host.recent_files(cx).iter().filter(move |file| file.parent().is_some_and(&lies_here))
        });
        let opened = here.filter_map(|file| Some(file.file_name()?.to_owned())).collect();
        let content = vcx.core.content();
        let sought_in = SoughtIn { opened, stamp: content.index_stamp(), content: content.version() };
        if self.sought_in.as_ref() == Some(&sought_in) {
            return;
        }
        let file = |name: &OsString| content.listing().find(name).filter(|&i| !content.listing().item(i).is_dir());
        self.item = sought_in.opened.iter().find_map(file);
        self.sought_in = Some(sought_in);
    }
}

/// Paints the checkered flag of a symbol whose left edge is at `x`, `height` high on the floor at `floor`; it waves
/// with `time` (seconds).
pub(super) fn flag(c: &mut Canvas, x: f32, floor: f32, height: f32, time: f32) {
    let (x, bottom) = (x.round() as i32 - 1, floor.round() as i32);
    let top = bottom - height.round() as i32 - RISE;
    fill(c, x, top - 1, x + 1, bottom, |_, _| POLE);
    let wave = (time * WAVES) as i32;
    for col in 0..CLOTH_W {
        // The cloth's far half swings up and down by a pixel.
        let sway = if col > CLOTH_W / 2 { (wave + col / 3) & 1 } else { 0 };
        for row in 0..CLOTH_H {
            let light = (col / SQUARE + row / SQUARE) % 2 == 0;
            let (px, py) = (x + 1 + col, top + row + sway);
            fill(c, px, py, px + 1, py + 1, |_, _| if light { LIGHT } else { DARK });
        }
    }
}

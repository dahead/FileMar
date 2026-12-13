//! The saved search dialog's small line icons, drawn with the pen in a 16 × 16 box so they follow the theme: browse
//! (an open folder), the switches below the folder (subfolders as a little tree, hidden items as an eye) and the
//! kinds of items found (a file and a folder, a file, a folder).

use crate::toolbar::glyphs::{self, Glyph};
use crate::widgets::pen::{self, Pen};
use filemar_fs::listing::Kind;
use gpui::{AnyElement, IntoElement as _, Rgba};

/// A switch of the folder row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FolderSwitch {
    Subfolders,
    Hidden,
}

/// A file: a sheet with its upper right corner folded, `x`/`y` its center, `w`×`h` its size.
fn file(p: &mut Pen, x: f32, y: f32, w: f32, h: f32) {
    let (l, r, t, b) = (x - w / 2.0, x + w / 2.0, y - h / 2.0, y + h / 2.0);
    let fold = w * 0.38;
    p.outline(&[(l, t), (r - fold, t), (r, t + fold), (r, b), (l, b)]);
    p.polyline(&[(r - fold, t), (r - fold, t + fold), (r, t + fold)]);
}

/// A folder: a box with a tab on its upper left, `x`/`y` its center, `w`×`h` its size.
fn folder(p: &mut Pen, x: f32, y: f32, w: f32, h: f32) {
    let (l, r, t, b) = (x - w / 2.0, x + w / 2.0, y - h / 2.0, y + h / 2.0);
    let tab = w * 0.36;
    p.outline(&[(l, t), (l + tab, t), (l + tab + 1.5, t + 1.5), (r, t + 1.5), (r, b), (l, b)]);
}

/// Browse: an open folder.
pub(super) fn browse(color: Rgba) -> AnyElement {
    pen::icon(16.0, color, |p| {
        p.polyline(&[(-7.0, 5.5), (-7.0, -5.0), (-2.0, -5.0), (-0.5, -3.5), (5.5, -3.5), (5.5, -1.0)]);
        p.outline(&[(-7.0, 5.5), (-4.5, -1.0), (7.5, -1.0), (5.0, 5.5)]);
    })
    .into_any_element()
}

/// A switch of the folder row, `on` drawn filled where it has a filled form (the eye).
pub(super) fn folder_switch(switch: FolderSwitch, on: bool, color: Rgba) -> AnyElement {
    match switch {
        // A folder with two subfolders hanging below it.
        FolderSwitch::Subfolders => pen::icon(16.0, color, |p| {
            folder(p, -3.0, -4.5, 9.0, 5.0);
            p.polyline(&[(-5.5, -2.0), (-5.5, 4.5), (-1.5, 4.5)]);
            p.line((-5.5, 0.5), (-1.5, 0.5));
            p.rect(3.5, 0.5, 6.0, 3.0);
            p.rect(3.5, 4.5, 6.0, 3.0);
        })
        .into_any_element(),
        FolderSwitch::Hidden => glyphs::icon(Glyph::Eye, color, on).into_any_element(),
    }
}

/// A kind of items found.
pub(super) fn kind(kind: Kind, color: Rgba) -> AnyElement {
    pen::icon(16.0, color, move |p| match kind {
        Kind::Any => {
            file(p, -3.5, -2.0, 7.0, 10.0);
            folder(p, 3.5, 3.0, 8.0, 6.0);
        }
        Kind::Files => file(p, 0.0, 0.0, 10.0, 14.0),
        Kind::Folders => folder(p, 0.0, 0.0, 14.0, 11.0),
    })
    .into_any_element()
}

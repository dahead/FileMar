//! Own line glyphs of places, drawn while the system's icon loads or when the system has none (a minimal icon
//! theme), so a drive or This PC never shows as a plain folder first. Folder-shaped places (user folders, cloud
//! roots) keep the folder glyph; cloud folders carry their provider's badge on it (rsync pairs: sync arrows); the
//! trash is the command bar's Delete glyph.

use crate::widgets::pen::{self, Pen};
use filemar_core::cloud::CloudSign;
use filemar_platform::PlaceIcon;
use gpui::{AnyElement, IntoElement as _, ParentElement as _, Rgba, Styled as _, div, px};

/// The glyph of `place` in a `size` × `size` box: `folder` fills folder-shaped places, `line` draws the others.
pub(crate) fn glyph(place: PlaceIcon, size: f32, folder: Rgba, line: Rgba) -> AnyElement {
    if let Some(badge) = Badge::of(place) {
        // The badge sits on the folder's lower right, in the line color over a small plate of the folder color.
        let side = size * 0.62;
        let mark = pen::icon(side, line, move |p| badge.paint(p, side / 16.0));
        return div()
            .relative()
            .size(px(size))
            .flex_none()
            .child(crate::glyphs::folder(size, folder))
            .child(div().absolute().right(px(-size * 0.08)).bottom(px(-size * 0.08)).child(mark))
            .into_any_element();
    }
    if place.is_folder() {
        return crate::glyphs::folder(size, folder).into_any_element();
    }
    pen::icon(size, line, move |p| paint(p, place, size / 16.0)).into_any_element()
}

/// What marks a folder glyph as one that is kept in sync.
#[derive(Clone, Copy)]
enum Badge {
    /// A sync client's: a cloud with the provider's sign.
    Cloud(CloudSign),
    /// An rsync pair's: two arrows chasing each other.
    Arrows,
}

impl Badge {
    fn of(place: PlaceIcon) -> Option<Badge> {
        match place {
            PlaceIcon::Cloud(provider) => Some(Badge::Cloud(provider.sign())),
            PlaceIcon::SyncPair => Some(Badge::Arrows),
            _ => None,
        }
    }

    /// Draws in a 16 × 16 design box scaled by `k`.
    fn paint(self, p: &mut Pen, k: f32) {
        p.set_width(1.6 * k);
        match self {
            Badge::Cloud(sign) => paint_cloud(p, sign, k),
            Badge::Arrows => paint_arrows(p, k),
        }
    }
}

fn paint_arrows(p: &mut Pen, k: f32) {
    let at = |x: f32, y: f32| (x * k, y * k);
    p.polyline(&[at(-5.5, -1.0), at(-4.0, -5.0), at(4.0, -5.0)]);
    p.polyline(&[at(2.0, -7.0), at(4.5, -5.0), at(2.0, -3.0)]);
    p.polyline(&[at(5.5, 1.0), at(4.0, 5.0), at(-4.0, 5.0)]);
    p.polyline(&[at(-2.0, 7.0), at(-4.5, 5.0), at(-2.0, 3.0)]);
}

/// The cloud, a flat base and two bumps, with `sign` in it.
fn paint_cloud(p: &mut Pen, sign: CloudSign, k: f32) {
    let at = |x: f32, y: f32| (x * k, y * k);
    p.polyline(&[at(-6.5, 4.5), at(6.5, 4.5)]);
    p.circle(-3.0 * k, 1.5 * k, 3.0 * k);
    p.circle(2.0 * k, 0.0, 4.5 * k);
    match sign {
        CloudSign::Blank => {}
        CloudSign::Square => p.rect(0.0, 1.5 * k, 3.0 * k, 3.0 * k),
        CloudSign::Triangle => p.outline(&[at(0.0, -1.0), at(2.0, 3.0), at(-2.0, 3.0)]),
        CloudSign::TwoDots => {
            p.fill_circle(-1.8 * k, 2.0 * k, 0.9 * k);
            p.fill_circle(1.8 * k, 2.0 * k, 0.9 * k);
        }
        CloudSign::Bar => p.fill_rect(0.0, 2.0 * k, 3.0 * k, 2.0 * k),
        CloudSign::Dot => p.fill_circle(0.0, 2.0 * k, 1.0 * k),
    }
}

/// Draws in a 16 × 16 design box scaled by `k`.
fn paint(p: &mut Pen, place: PlaceIcon, k: f32) {
    p.set_width(1.3 * k);
    let at = |x: f32, y: f32| (x * k, y * k);
    match place {
        PlaceIcon::ThisPc => {
            // A monitor on its stand.
            p.rect(0.0, -1.5 * k, 13.0 * k, 9.0 * k);
            p.line(at(0.0, 3.0), at(0.0, 6.0));
            p.line(at(-3.5, 6.5), at(3.5, 6.5));
        }
        PlaceIcon::FixedDrive => {
            // A flat drive case with its light.
            p.rect(0.0, 1.0 * k, 14.0 * k, 7.0 * k);
            p.fill_circle(4.0 * k, 1.0 * k, 1.0 * k);
            p.line(at(-5.0, 1.0), at(0.5, 1.0));
        }
        PlaceIcon::RemovableDrive => {
            // A USB stick: body and plug.
            p.rect(0.0, 2.5 * k, 7.0 * k, 9.0 * k);
            p.rect(0.0, -4.5 * k, 4.0 * k, 5.0 * k);
        }
        PlaceIcon::OpticalDrive => {
            p.circle(0.0, 0.0, 6.5 * k);
            p.circle(0.0, 0.0, 1.8 * k);
        }
        PlaceIcon::NetworkDrive | PlaceIcon::NetworkDriveOff => {
            // A drive on a cable.
            p.rect(0.0, -2.5 * k, 14.0 * k, 6.0 * k);
            p.fill_circle(4.0 * k, -2.5 * k, 0.9 * k);
            p.line(at(0.0, 0.5), at(0.0, 5.5));
            p.line(at(-6.0, 5.5), at(6.0, 5.5));
        }
        PlaceIcon::Trash => {
            // The command bar's Delete glyph.
            p.line(at(-6.0, -4.0), at(6.0, -4.0));
            p.polyline(&[at(-2.0, -4.0), at(-2.0, -6.5), at(2.0, -6.5), at(2.0, -4.0)]);
            p.polyline(&[at(-4.5, -4.0), at(-3.7, 6.5), at(3.7, 6.5), at(4.5, -4.0)]);
            p.line(at(-1.2, -1.5), at(-1.0, 4.0));
            p.line(at(1.2, -1.5), at(1.0, 4.0));
        }
        // Folder-shaped places are drawn by `glyph`.
        _ => {}
    }
}

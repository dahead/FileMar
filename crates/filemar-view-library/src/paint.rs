//! One frame of the library: the bookcase kept fitting the tab's folder, the boards in view laid out and their
//! shelves read, then the back wall, the boards (a subfolder's in its folder color), the brass plates, the volumes
//! (books with bands and their names running up the spine, cartons with tape, face-out e-books with their cover
//! where the thumbnailer makes one, boxes with a lid and a label), the end pieces and the outlines of shelves still
//! being read, with the selected, hovered, keyboard's and drop states on top.

use super::Library;
use super::ShelfState;
use super::layout::shade_of;
use crate::model::{Shelf, SubShelf, Volume};
use crate::spot::{Hit, Spot};
use crate::theme::{self as ts, LibraryColors};
use filemar_fs::listing::Ext;
use filemar_fs::path::LocalPath;
use filemar_fs::tree::FileClass;
use filemar_i18n::t;
use filemar_ui_base::color::RgbExt;
use filemar_ui_base::color::RgbaExt as _;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::{Align, Painter, Size, faded};
use filemar_ui_base::theme::mix;
use filemar_view::media_tiles::{self, Picture, PictureFit};
use filemar_view::paint::IconCtx;
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_host::{IconGeneration, LocalItem, ThumbStamp, Thumbnail, with_icons};
use gpui::App;
use gpui::{Bounds, Hitbox, Pixels, Rgba, Window};

/// What a volume is painted from.
struct Piece<'a> {
    name: &'a str,
    /// The extension and class of a file, from its listing.
    ext: Option<&'a Ext>,
    class: FileClass,
    volume: Volume,
    /// Its folder color (a box) and its opacity.
    color: Option<Rgba>,
    fade: f32,
    /// Where its cover comes from (an e-book on this computer).
    cover: Option<Cover<'a>>,
}

/// What an e-book's cover is asked from the thumbnailer with: the file's folder and name, and its stamp.
struct Cover<'a> {
    folder: std::borrow::Cow<'a, LocalPath>,
    name: &'a std::ffi::OsStr,
    stamp: ThumbStamp,
}

impl Library {
    pub(crate) fn paint_frame(
        &mut self,
        vcx: &mut ViewMut<'_>,
        bounds: Bounds<Pixels>,
        hitbox: Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        let whole = Rect::from_bounds(bounds);
        vcx.core.viewport_mut().set_body(whole);
        vcx.core.viewport_mut().set_origin(whole.min);
        self.map.set_area(whole);
        self.sync(vcx, cx);
        self.rows(vcx);
        self.clamp_scroll();
        self.layout(vcx);
        self.read_in_view(vcx);
        let colors = LibraryColors::new(vcx.core.palette());
        let pointer = V2::from_point(window.mouse_position());
        vcx.core.pointer_mut().pos = pointer;
        let over = hitbox.is_hovered(window);
        let old_tip = self.tip_spot(&vcx.read()).map(|t| t.spot);
        let free = over && !self.drops.pressing();
        let hovered = if free { self.spot(pointer) } else { None };
        let tip = hovered.and_then(|s| Some((self.rect(s)?, s)));
        self.hover.set(hovered, tip);
        let thumbs = vcx.host().prefs(cx).thumbnails.shown() && self.local(&vcx.read());
        let scale = window.scale_factor();
        with_icons(vcx.host(), cx, |icons, cx| {
            vcx.core.icon_generation(icons);
            icons.drop_evicted(window, cx);
            let mut pt = Painter::new(window, cx);
            let mut ic = IconCtx::new(icons, scale, thumbs, vcx.core, &pt);
            pt.clipped(whole, |pt| {
                self.paint_library_case(&vcx.read(), pt, &colors);
                self.paint_library_volumes(&vcx.read(), pt, &colors, &mut ic);
            });
            filemar_view::paint::icons_painted(vcx.core, &mut pt, &mut ic);
        });
        if self.tip_spot(&vcx.read()).map(|t| t.spot) != old_tip {
            vcx.notify(); // the tooltip target moved (render places it)
        }
    }

    /// The back wall, the boards in view and what stands on a shelf that is not read: the outlines of books while it
    /// is read, why it could not be.
    fn paint_library_case(&self, vcx: &ViewRead<'_>, pt: &mut Painter, colors: &LibraryColors) {
        pt.rect(self.map.area(), 0.0, colors.wall);
        let (left, right) = (self.map.area().left() + ts::MARGIN, self.map.area().right() - ts::MARGIN);
        let tallest = ts::SHELF_H - ts::BOARD - ts::HEADROOM;
        for in_view in &self.boards {
            let top = in_view.top;
            let board = self.board(in_view.board);
            let base = top + ts::SHELF_H - ts::BOARD;
            if self.drops.is_drop(Spot::Plate(board.shelf())) {
                pt.rect(
                    Rect::from_min_max(v2(left, top + ts::HEADROOM / 2.0), v2(right, base)),
                    ts::RADIUS,
                    colors.drop,
                );
            }
            let sub = board.shelf().sub();
            let dir = sub.and_then(|s| self.shelved(vcx)?.dir(s));
            let paint = dir.and_then(|i| vcx.folder_color(i).map(|c| mix(c.to_rgba(), colors.board, 0.45)));
            let plank = Rect::from_min_max(v2(left, base), v2(right, base + ts::BOARD));
            pt.rect(plank, ts::RADIUS, paint.unwrap_or(colors.board));
            pt.rect(Rect::from_min_size(plank.min, v2(plank.width(), 2.0)), 0.0, colors.board_edge);
            if sub.is_none() {
                continue;
            }
            let x = left + ts::PLATE_W;
            let name = dir.map(|i| vcx.core.listing().os_name(i));
            match name.and_then(|n| self.shelves.get(n)) {
                Some(ShelfState::Read(_)) => {}
                Some(ShelfState::Failed { .. }) => {
                    let y = base - tallest / 2.0;
                    pt.text(v2(x, y), Align::Left, t("library.unreadable"), Size::Small, colors.text_dim);
                }
                // Being read, or waiting for a reader.
                _ => {
                    let mut x = x;
                    for w in ts::PLACEHOLDER {
                        let h = tallest * ts::height(Volume::Paperback, w / ts::SPINE_MAX);
                        pt.stroke(Rect::from_min_size(v2(x, base - h), v2(w, h)), ts::RADIUS, 1.0, colors.outline);
                        x += w + ts::GAP;
                    }
                }
            }
        }
    }

    /// The plates, volumes and end pieces of the last layout with their states.
    fn paint_library_volumes(&self, vcx: &ViewRead<'_>, pt: &mut Painter, colors: &LibraryColors, ic: &mut IconCtx) {
        // The books selected on the shelf painted now (looked up once per shelf, not per book).
        let mut deep: Option<(SubShelf, Option<&std::collections::HashMap<std::ffi::OsString, _>>)> = None;
        for hit in self.map.hits() {
            let r = hit.rect;
            match hit.spot {
                Spot::Plate(s) => self.paint_library_plate(vcx, pt, colors, r, s),
                Spot::More(s) => {
                    pt.rect(r, ts::RADIUS, colors.more);
                    let text = format!("+{}", self.more(vcx, s));
                    pt.text(r.center(), Align::Center, &text, Size::Small, colors.text);
                }
                Spot::Book(..) => {
                    let Some(piece) = self.piece(vcx, hit) else { continue };
                    paint_volume(pt, colors, r, &piece, ic, vcx.core.content().icon_id());
                }
            }
            let selected = match (hit.spot, self.item(vcx, hit.spot)) {
                (_, Some(item)) => vcx.core.sel().is_selected(item),
                (Spot::Book(Shelf::Sub(s), k), None) if !vcx.core.deep().is_empty() => {
                    if deep.is_none_or(|(shelf, _)| shelf != s) {
                        let folder = self.shelf_path(vcx, Shelf::Sub(s));
                        deep = Some((s, folder.and_then(|p| vcx.core.deep().of(&p))));
                    }
                    let names = deep.and_then(|(_, names)| names);
                    let read = self.shelf(vcx, s);
                    let name = read.and_then(|r| Some(r.shelf().listing.os_name(*r.shown().get(k as usize)?)));
                    names.zip(name).is_some_and(|(names, name)| names.contains_key(name))
                }
                _ => false,
            };
            if self.drops.is_drop(hit.spot) && matches!(hit.spot, Spot::Book(..)) {
                pt.rect(r, ts::RADIUS, colors.drop);
            }
            if self.hover.is_hovered(hit.spot) {
                pt.rect(r, ts::RADIUS, colors.hover);
            }
            if selected {
                pt.stroke(r, ts::RADIUS, ts::OUTLINE, colors.selected);
            }
            if vcx.core.viewport().keyboard_focus() && self.picks.is_cursor(hit.spot) {
                let ring = r.shrink2(v2(-ts::OUTLINE, -ts::OUTLINE));
                pt.stroke(ring, ts::RADIUS + ts::OUTLINE, 1.0, colors.focus_ring);
            }
        }
    }

    /// A shelf's brass plate: the folder's name and how many items its shelf holds (once known).
    fn paint_library_plate(&self, vcx: &ViewRead<'_>, pt: &mut Painter, colors: &LibraryColors, r: Rect, s: Shelf) {
        pt.rect(r, ts::RADIUS, colors.plate);
        let item = s.sub().and_then(|sub| self.shelved(vcx)?.dir(sub));
        let name = match item {
            Some(i) => vcx.display_name(i),
            None => vcx
                .core
                .folder()
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_else(|| vcx.core.folder().to_str().unwrap_or("")),
        };
        let max = r.width() - 2.0 * ts::TEXT_PAD;
        let x = r.left() + ts::TEXT_PAD;
        let (line, _) = pt.name_line_in(name, Size::Small, colors.plate_text, max);
        pt.line(&line, x, r.top() + r.height() * 0.32, Size::Small);
        let count = match self.shelf_count(vcx, s) {
            Some(n) => {
                let mut num = String::new();
                filemar_ui_base::format::thousands(n as u64, &mut num);
                filemar_i18n::tn!("common.items", n, num)
            }
            None => "…".to_owned(),
        };
        pt.text(v2(x, r.top() + r.height() * 0.7), Align::Left, &count, Size::Small, colors.plate_dim);
    }

    /// What the volume of `hit` is painted from.
    fn piece<'a>(&'a self, vcx: &'a ViewRead<'_>, hit: &Hit) -> Option<Piece<'a>> {
        let Spot::Book(shelf, k) = hit.spot else { return None };
        let Shelf::Sub(s) = shelf else {
            let sh = self.shelved(vcx)?;
            let item = *sh.files.get(k as usize)?;
            let i = item;
            let it = vcx.core.listing().item(i);
            let volume = sh.volumes[k as usize];
            let color = it.is_dir().then(|| vcx.folder_color(item).map(RgbExt::to_rgba)).flatten();
            let cover = (volume == Volume::Ebook && !vcx.status().in_search)
                .then(|| self.local_shelf(vcx, shelf))
                .flatten()
                .map(|folder| Cover { folder, name: vcx.core.listing().os_name(i), stamp: ThumbStamp::of(it) });
            let (name, ext) = (vcx.display_name(i), vcx.core.listing().ext(i));
            let fade = vcx.fade(item, it);
            return Some(Piece { name, ext, class: FileClass::of(ext), volume, color, fade, cover });
        };
        let read = self.shelf(vcx, s)?;
        let &i = read.shown().get(k as usize)?;
        let listing = &read.shelf().listing;
        let it = listing.item(i);
        let volume = read.shelf().volumes[i];
        let color = read.colors().get(k as usize).copied().flatten().map(RgbExt::to_rgba);
        let fade = if it.is_hidden() { filemar_ui_base::theme::metrics::HIDDEN_OPACITY } else { 1.0 };
        let cover = (volume == Volume::Ebook).then(|| self.local_shelf(vcx, shelf)).flatten().map(|folder| Cover {
            folder,
            name: listing.os_name(i),
            stamp: ThumbStamp::of(it),
        });
        let ext = listing.ext(i);
        Some(Piece { name: listing.name(i), ext, class: FileClass::of(ext), volume, color, fade, cover })
    }
}

/// Paints one volume into `r`.
fn paint_volume(
    pt: &mut Painter,
    colors: &LibraryColors,
    r: Rect,
    piece: &Piece,
    ic: &mut IconCtx,
    generation: Option<IconGeneration>,
) {
    let shade = shade_of(piece.name);
    let fade = |c: Rgba| if piece.fade < 1.0 { faded(c, piece.fade) } else { c };
    match piece.volume {
        Volume::Paperback | Volume::Tall | Volume::Carton => {
            let fill = fade(colors.book(piece.class, shade));
            pt.rect(r, ts::RADIUS, fill);
            let band = fade(colors.band(fill));
            let (top_band, bottom_band) = (r.top() + r.height() * ts::BAND_AT, r.bottom() - r.height() * ts::BAND_AT);
            if piece.volume == Volume::Carton {
                // Packing tape across the middle.
                let tape = Rect::from_center_size(r.center(), v2(r.width(), ts::TAPE));
                pt.rect(tape, 0.0, band);
            } else {
                let h = (r.height() * ts::BAND_SHARE).max(ts::BAND_MIN);
                pt.rect(Rect::from_min_size(v2(r.left(), top_band), v2(r.width(), h)), 0.0, band);
                pt.rect(Rect::from_min_size(v2(r.left(), bottom_band - h), v2(r.width(), h)), 0.0, band);
            }
            if r.width() >= ts::SPINE_TEXT_MIN {
                // The name runs up between the bands.
                let max = bottom_band - top_band - 2.0 * ts::SPINE_TEXT_PAD;
                let (line, _) = pt.name_line_in(piece.name, Size::Small, fill.text_on(), max);
                pt.line_up(&line, r.center().x, bottom_band - ts::SPINE_TEXT_PAD, Size::Small);
            }
        }
        Volume::Ebook => {
            let fill = fade(colors.book(FileClass::Document, shade));
            pt.rect(r, ts::RADIUS, fill);
            let px = (r.height() * ic.scale).round() as u32;
            let wanted = piece.cover.as_ref().filter(|_| ic.thumbnails).zip(generation);
            let cover = wanted.map(|(cover, generation)| {
                ic.icons.thumbnail(LocalItem::In(&cover.folder, cover.name), cover.stamp, px, generation)
            });
            // The title printed on a book without a cover: held back while the cover may still come at once.
            let title = match &cover {
                Some(Thumbnail::Here(icon)) => ic.under(icon.arrived),
                Some(missing) => ic.stand_in(missing),
                None => 1.0,
            };
            if title > 0.0 {
                pt.faded(title, |pt| paint_title(pt, r, piece, fill.text_on()));
            }
            if let Some(Thumbnail::Here(icon)) = &cover {
                let visible = ic.arriving(icon.arrived) * piece.fade;
                media_tiles::picture(pt, r, Picture::of(icon), PictureFit::Whole, visible);
            }
        }
        Volume::Box => {
            let fill = fade(piece.color.unwrap_or(colors.folder));
            pt.rect(r, ts::RADIUS, fill);
            let lid = Rect::from_min_size(r.min, v2(r.width(), (r.height() * ts::LID_SHARE).max(ts::BAND_MIN)));
            pt.rect(lid, ts::RADIUS, fade(colors.band(fill)));
            let center = v2(r.center().x, r.center().y + lid.height() / 2.0);
            let card = Rect::from_center_size(center, v2(r.width() - 2.0 * ts::CARD_INSET, ts::CARD_H));
            pt.rect(card, ts::RADIUS, fade(colors.card(fill)));
            let (line, _) = pt.name_line_in(piece.name, Size::Small, colors.plate_text, card.width() - ts::CARD_INSET);
            pt.line(&line, card.left() + ts::CARD_INSET / 2.0, card.center().y, Size::Small);
        }
    }
}

/// Prints the title of an e-book without a cover onto it, its extension at the foot.
fn paint_title(pt: &mut Painter, r: Rect, piece: &Piece, text: Rgba) {
    let stem = piece.ext.map_or(piece.name, |_| Ext::split(piece.name).0);
    let (line, _) = pt.name_line_in(stem, Size::Small, text, r.width() - ts::TEXT_PAD);
    pt.line(&line, r.left() + ts::TEXT_PAD / 2.0, r.top() + r.height() * ts::COVER_TITLE, Size::Small);
    let ext = piece.ext.map_or("", Ext::as_str);
    let at = v2(r.center().x, r.bottom() - r.height() * ts::COVER_TITLE / 2.0);
    pt.text(at, Align::Center, ext, Size::Small, text);
}

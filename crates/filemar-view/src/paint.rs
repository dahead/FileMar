//! Drawing pieces shared by all views: item background with its states, item icons (thumbnail, own icon, colored
//! folder, type icon, drawn fallback while loading, link arrow, a favorite's star) of the list's own items and of
//! the items of a folder a view read beside them, and the cloud status glyph. Icons that arrive after a list shows
//! other items fade in as its `IconReveal` says, over what they replace.

use super::core::ListCore;
use super::view_cx::ViewRead;
use crate::icon::{Arrival, Entrance, Icon, IconGeneration, ItemAt, LocalItem, ThumbStamp, Thumbnail};
use crate::view_host::ItemIcons;
use filemar_core::folder_colors::Rgb;
use filemar_fs::listing::{CloudState, FileItem};
use filemar_fs::listing::{ItemIx, Listing, Row};
use filemar_fs::path::Place;
use filemar_platform::PlaceIcon;
use filemar_ui_base::anim::{self, Motion};
use filemar_ui_base::color::RgbExt;
use filemar_ui_base::geom::{Rect, V2, v2};
use filemar_ui_base::text::{Align, Painter, Size, faded};
use filemar_ui_base::theme::look::{ItemForm, ItemSkin, ItemStanding, Run};
use filemar_ui_base::theme::{Palette, mix};
use gpui::Rgba;

/// Error text (Fluent's critical red; the palettes have no error color yet).
pub const ERROR: Rgba = Rgba { r: 0.77, g: 0.17, b: 0.11, a: 1.0 };

#[derive(Clone, Copy, Default)]
pub struct ItemState {
    pub selected: bool,
    pub hovered: bool,
    pub pressed: bool,
    /// Keyboard focus ring (only after keyboard navigation).
    pub focused: bool,
    /// A drag is over this folder and would drop into it.
    pub drop_target: bool,
    /// The list is the unfocused half of a split view: a selection is gray.
    pub inactive: bool,
    /// Its place among the selected rows right above and below it.
    pub run: Run,
}

impl ItemState {
    /// The state of `item`, shown in `row` of a grid of rows.
    pub fn of(core: &ListCore, item: ItemIx, row: Row) -> Self {
        ItemState {
            selected: core.sel().is_selected(item),
            hovered: core.pointer().hovered == Some(row) && core.pointer().band.is_none(),
            pressed: core.pointer().pressed == Some(row),
            focused: core.viewport().keyboard_focus() && core.sel().cursor() == Some(item),
            drop_target: core.viewport().drop_row() == Some(row),
            inactive: core.viewport().inactive(),
            run: Run::Alone,
        }
    }

    /// The same in a view that lays its rows below each other: `joined(row)` tells whether the row `row` belongs to
    /// the same block of rows as this one.
    pub fn in_run(self, core: &ListCore, row: Row, joined: impl Fn(Row) -> bool) -> Self {
        let selected = |other: Row| {
            other != row && joined(other) && other.item(core.shown().view()).is_some_and(|i| core.sel().is_selected(i))
        };
        let run = if self.selected { Run::of(selected(row.back(1)), selected(row.forward(1))) } else { Run::Alone };
        ItemState { run, ..self }
    }
}

/// Fill of the shaded rows of the details view's alternating row colors: a trace of the text color, like the hover
/// fill but lighter.
pub fn stripe(p: &Palette) -> Rgba {
    mix(p.content, p.text, 0.035)
}

impl ItemState {
    /// As the look's skins tell items apart.
    fn standing(self) -> ItemStanding {
        ItemStanding {
            chosen: self.selected || self.drop_target,
            touched: self.hovered || self.pressed || self.drop_target,
            pressed: self.pressed,
            idle: self.inactive && !self.drop_target,
            run: self.run,
        }
    }
}

/// Where a list item is painted.
#[derive(Clone, Copy, Debug)]
pub enum ItemPlace {
    Row(Rect),
    /// A cell with its icon above the name.
    Cell {
        cell: Rect,
        icon: Rect,
    },
}

/// How far the ground of a selected cell reaches beyond its icon.
const ICON_GROUND: f32 = 5.0;

impl ItemPlace {
    fn form(self) -> ItemForm {
        match self {
            ItemPlace::Row(_) => ItemForm::Row,
            ItemPlace::Cell { .. } => ItemForm::Cell,
        }
    }

    /// The whole item.
    fn rect(self) -> Rect {
        match self {
            ItemPlace::Row(rect) | ItemPlace::Cell { cell: rect, .. } => rect,
        }
    }

    /// Where the ground of `skin` goes: around the icon alone when the name has a plate of its own.
    fn ground(self, skin: &ItemSkin) -> Rect {
        match self {
            ItemPlace::Cell { icon, .. } if skin.plate.is_some() => icon.shrink2(v2(-ICON_GROUND, -ICON_GROUND)),
            ItemPlace::Row(rect) | ItemPlace::Cell { cell: rect, .. } => rect,
        }
    }
}

/// Ground and focus ring of the item at `place` (subtle hover, selection in the accent color, darker while pressed);
/// returns its skin for what is painted on it.
pub fn background(painter: &mut Painter, place: ItemPlace, st: ItemState, p: &Palette) -> ItemSkin {
    let skin = p.item(place.form(), st.standing());
    if let Some(ground) = &skin.ground {
        painter.surface(place.ground(&skin), ground, 0.0);
    }
    if st.drop_target {
        painter.stroke(place.rect(), p.control_radius(), 1.0, p.accent);
    } else if let Some(line) = skin.focus_line.filter(|_| st.focused) {
        painter.stroke(place.rect(), p.control_radius(), 1.0, line);
    }
    skin
}

/// What [`icon`] needs besides the item, and what a paint's icons were like ([`icons_painted`]).
pub struct IconCtx<'a> {
    pub icons: &'a mut (dyn ItemIcons + 'static),
    pub scale: f32,
    pub thumbnails: bool,
    pub palette: &'static Palette,
    /// How visible the icons of this paint are.
    entrance: Entrance,
    /// An icon or picture of the list's items was painted.
    drew: bool,
    /// One was painted that is still coming into view.
    fading: bool,
    /// A picture is not ready that the view gets by itself, not from the icon cache.
    awaits: bool,
}

impl<'a> IconCtx<'a> {
    /// For a paint of the view of `core` with `painter`; `thumbnails`: whether files show their thumbnails.
    pub fn new(
        icons: &'a mut (dyn ItemIcons + 'static),
        scale: f32,
        thumbnails: bool,
        core: &ListCore,
        painter: &Painter,
    ) -> IconCtx<'a> {
        let motion = filemar_ui_base::theme::settings(painter.cx).map(Motion::of).unwrap_or_default();
        let (now, since) = (anim::now(), icons.coming_since());
        IconCtx {
            icons,
            scale,
            thumbnails,
            palette: core.palette(),
            entrance: Entrance::new(core.content().icon_reveal().along_with(since), now, motion),
            drew: false,
            fading: false,
            awaits: false,
        }
    }

    /// The view paints a picture of its own that arrived at `arrived`: how visible (0…1) it is.
    pub fn arriving(&mut self, arrived: Arrival) -> f32 {
        self.painted(self.entrance.image(arrived))
    }

    /// The view paints something in place of `missing`, which is not there: how visible (0…1) that is.
    pub fn stand_in(&mut self, missing: &Thumbnail) -> f32 {
        self.painted(self.entrance.stand_in(missing))
    }

    /// How visible (0…1) what stood in for a picture that arrived at `arrived` still is under it.
    pub fn under(&self, arrived: Arrival) -> f32 {
        self.entrance.under(arrived, None)
    }

    /// The view waits for a picture it gets by itself, not from the icon cache: the others are held back for it like
    /// for an icon. The view repaints the list when it arrives.
    pub fn awaits(&mut self) {
        self.drew = true;
        self.awaits = true;
    }

    /// Something was painted `visible` (0…1).
    fn painted(&mut self, visible: f32) -> f32 {
        self.drew = true;
        self.fading |= visible < 1.0;
        visible
    }
}

/// The view of `core` has painted its icons with `c`: the list is painted again when the icons that were not
/// ready arrive, and for the next frame while icons are held back or fade in.
pub fn icons_painted(core: &mut ListCore, painter: &mut Painter, c: &mut IconCtx) {
    let missed = c.icons.take_missed();
    if missed {
        c.icons.wait(core.list_id());
    }
    if core.icons_painted(c.entrance, c.drew, missed || c.awaits) || c.fading {
        anim::request_frame(painter.window, painter.cx);
    }
}

/// The images an item's picture is made of: the best one there is of those it could show, asked for best first,
/// and, while that one fades in, the next one there is, which it replaces.
#[derive(Default)]
struct Layers {
    top: Option<Icon>,
    below: Option<Icon>,
    /// The file's thumbnail, which the images stand in for while it is not there.
    missing: Thumbnail,
}

impl Layers {
    /// Whether another image is still wanted: none is there yet, or the one there fades in and nothing is under it.
    fn wants_more(&self, c: &IconCtx) -> bool {
        match (&self.top, &self.below) {
            (None, _) => true,
            (Some(top), None) => c.entrance.image(top.arrived) < 1.0,
            (Some(_), Some(_)) => false,
        }
    }

    /// Takes the next image the item could show, if there is one.
    fn offer(&mut self, icon: Option<Icon>) {
        let slot = if self.top.is_none() { &mut self.top } else { &mut self.below };
        if slot.is_none() {
            *slot = icon;
        }
    }
}

/// Draws the icon of `item` centered in `rect` (`size` = icon size in points); `under` is the color below it
/// (faded items blend towards it).
pub fn icon(
    list: &ViewRead<'_>,
    painter: &mut Painter,
    c: &mut IconCtx,
    rect: Rect,
    item: ItemIx,
    size: f32,
    under: Rgba,
) {
    let i = item;
    let it = &list.core.listing()[i];
    let px = (size * c.scale).round() as u32;
    let ext = list.core.listing().ext(i);
    let generation = list.core.content().icon_id();
    let mut found = Layers::default();
    // Where the item lies on the disk: search results in subfolders, the items of the trash and of tag and compare
    // views elsewhere. Its path is built only when its icon or thumbnail is asked for.
    let at = list.item_at(i);
    // Items on a server or inside an archive are not files on this computer: their type's icon (no file is read).
    let local = list.local_item(i);
    // Icons of the files themselves belong to the list's requests, which its paint makes first.
    let local = local.zip(generation);
    if let Some((item, generation)) = local.filter(|_| c.thumbnails) {
        thumbnail(c, &mut found, item, ThumbStamp::for_thumbnail(it), px, generation);
    }
    if let Some((item, generation)) =
        local.filter(|_| found.wants_more(c) && c.icons.needs_item_icon(ext, it.kind(), it.attrs()))
    {
        found.offer(c.icons.item_icon(item, px, generation));
    }
    let color = if it.is_dir() { list.folder_color(item) } else { None };
    // A drive or user folder: its own icon, unless a color the user chose paints a folder-shaped one.
    if found.wants_more(c)
        && let Some(place) = list.place(item).filter(|p| !(p.is_folder() && color.is_some()))
    {
        found.offer(c.icons.place_icon(place, at, px));
    }
    if found.wants_more(c)
        && let Some(col) = color
    {
        found.offer(c.icons.folder_icon(col, px));
    }
    if found.wants_more(c) {
        found.offer(c.icons.type_icon(&list.core.listing().file_type(i), px));
    }
    let look = Look { dir: it.is_dir(), folder: color, opacity: list.fade(item, it) };
    let drawn = picture(painter, c, rect, size, found, look);
    let target = drawn.target;
    let palette = c.palette;
    painter.faded(drawn.visible, |painter| {
        if list.is_unreachable(item) {
            crate::marks::unreachable_mark(painter, target);
        }
        if it.fs_error().is_some() {
            crate::marks::fs_error_mark(painter, target, palette);
        }
        if it.is_link() {
            link_mark(painter, target, palette);
        }
        crate::marks::badge(painter, target, list.compare_marks().and_then(|m| m.get(item).copied()), palette);
        if list.is_favorite(item) {
            crate::marks::favorite_mark(painter, target, under);
        }
    });
}

/// Asks for the thumbnail of `item`, shown at `px`, if it has one (`stamp`: what it is made from); an item without
/// one (a folder, a file only in the cloud) stands where a file's thumbnail would and only tells that size, so
/// thumbnails made ahead start before the first file comes into view.
fn thumbnail(
    c: &mut IconCtx,
    found: &mut Layers,
    item: LocalItem,
    stamp: Option<ThumbStamp>,
    px: u32,
    generation: IconGeneration,
) {
    match stamp {
        Some(stamp) => match c.icons.thumbnail(item, stamp, px, generation) {
            Thumbnail::Here(icon) => found.offer(Some(icon)),
            missing => found.missing = missing,
        },
        None => c.icons.shows_thumbnails_at(px, generation),
    }
}

/// How an item's picture is drawn besides the images found for it.
#[derive(Clone, Copy)]
struct Look {
    /// A folder: the drawn fallback is folder-shaped.
    dir: bool,
    /// The color the user gave the folder.
    folder: Option<Rgb>,
    /// How faded the item is shown (hidden and cut items).
    opacity: f32,
}

/// Where an item's picture was drawn, for the marks on it, and how visible (0…1) it is while it comes into view.
#[derive(Clone, Copy)]
struct Drawn {
    target: Rect,
    visible: f32,
}

/// Draws an item's picture centered in `rect` (`size` = icon size in points): the best image `found` for it, as
/// far as it has come into view, over what it replaces until then (the next image, or the drawn fallback); without
/// an image the drawn fallback.
fn picture(painter: &mut Painter, c: &mut IconCtx, rect: Rect, size: f32, found: Layers, look: Look) -> Drawn {
    let Some(top) = found.top else {
        let visible = c.stand_in(&found.missing);
        fallback(painter, c, rect, size, look, visible);
        return Drawn { target: Rect::from_center_size(rect.center(), v2(size, size)), visible };
    };
    let under = c.entrance.under(top.arrived, found.below.as_ref().map(|below| below.arrived));
    if under > 0.0 {
        match &found.below {
            Some(below) => {
                image(painter, c, rect, below, under * look.opacity);
            }
            None => fallback(painter, c, rect, size, look, under),
        }
    }
    let visible = c.painted(c.entrance.standing_in(top.arrived, &found.missing));
    let target = image(painter, c, rect, &top, visible * look.opacity);
    Drawn { target, visible: visible.max(under) }
}

/// An item of a folder that a view read beside the list's own items (a column of a parent
/// folder): where it lies, the icon requests it belongs to, the color the user gave it, the place it is, whether it
/// is a favorite and how faded it is shown.
pub struct ListedItem<'a> {
    pub listing: &'a Listing,
    pub item: ItemIx,
    /// The folder `listing` was read from.
    pub folder: &'a Place,
    /// The list's icon requests (`None`: only the type's icon is shown).
    pub generation: Option<IconGeneration>,
    /// The folder's color, if the user gave it or a folder above it one.
    pub color: Option<Rgb>,
    /// The place the item is (a user folder, a mount point), which picks its icon.
    pub place: Option<PlaceIcon>,
    /// The item is one of the user's favorites: a star on its icon.
    pub favorite: bool,
    pub opacity: f32,
}

/// Draws the icon of the listed item `at` centered in `rect` (`size` = icon size in points), as [`icon`] draws the
/// list's own items: its thumbnail, its own icon, a place's icon, a colored folder, its type's icon, the drawn
/// fallback while that loads, a link's arrow and a favorite's star; `under` is the color below it (a faded item
/// blends towards it).
pub fn listed_icon(painter: &mut Painter, c: &mut IconCtx, rect: Rect, at: &ListedItem<'_>, size: f32, under: Rgba) {
    let (listing, i) = (at.listing, at.item);
    let it = listing.item(i);
    let px = (size * c.scale).round() as u32;
    let folder = at.folder.local_folder();
    let local = folder.zip(at.generation).map(|(folder, of)| (LocalItem::In(folder, listing.os_name(i)), of));
    let mut found = Layers::default();
    if let Some((item, generation)) = local.filter(|_| c.thumbnails) {
        thumbnail(c, &mut found, item, ThumbStamp::for_thumbnail(it), px, generation);
    }
    if let Some((item, generation)) =
        local.filter(|_| found.wants_more(c) && c.icons.needs_item_icon(listing.ext(i), it.kind(), it.attrs()))
    {
        found.offer(c.icons.item_icon(item, px, generation));
    }
    let color = at.color.filter(|_| it.is_dir());
    // A user folder: its own icon, unless a color the user chose paints a folder-shaped one.
    if found.wants_more(c)
        && let Some(place) = at.place.filter(|_| color.is_none())
        && let Some(folder) = folder
    {
        found.offer(c.icons.place_icon(place, ItemAt::In(folder.as_path(), listing.os_name(i)), px));
    }
    if found.wants_more(c)
        && let Some(color) = color
    {
        found.offer(c.icons.folder_icon(color, px));
    }
    if found.wants_more(c) {
        found.offer(c.icons.type_icon(&listing.file_type(i), px));
    }
    let look = Look { dir: it.is_dir(), folder: color, opacity: at.opacity };
    let drawn = picture(painter, c, rect, size, found, look);
    let palette = c.palette;
    painter.faded(drawn.visible, |painter| {
        if it.is_link() {
            link_mark(painter, drawn.target, palette);
        }
        if at.favorite {
            crate::marks::favorite_mark(painter, drawn.target, under);
        }
    });
}

/// Draws `icon` centered in `rect`, scaled down to fit, at `opacity` (0…1); returns where it lies.
fn image(painter: &mut Painter, c: &IconCtx, rect: Rect, icon: &Icon, opacity: f32) -> Rect {
    let natural = v2(icon.width as f32 / c.scale, icon.height as f32 / c.scale);
    let scale = (rect.width() / natural.x).min(rect.height() / natural.y).min(1.0);
    let target = Rect::from_center_size(rect.center(), natural * scale);
    painter.faded(opacity, |painter| painter.image(target, &icon.image));
    target
}

/// The link arrow at the lower left corner of the icon in `icon` (symbolic links and junctions, like Explorer's
/// shortcut overlay): a small light square with an arrow bending up to the right.
fn link_mark(painter: &mut Painter, icon: Rect, p: &Palette) {
    let s = (icon.width() * 0.38).clamp(8.0, 16.0);
    let r = Rect::from_min_size(V2 { x: icon.min.x, y: icon.max.y - s }, v2(s, s));
    painter.rect(r, 2.0, gpui::white().into());
    painter.stroke(r, 2.0, 1.0, mix(p.text_tertiary, gpui::white().into(), 0.3));
    let arrow = gpui::rgb(0x0F6CBD);
    let width = (s / 8.0).max(1.2);
    let (a, b) = (r.min + v2(s * 0.28, s * 0.78), r.min + v2(s * 0.72, s * 0.3));
    painter.polyline(&[a, r.min + v2(s * 0.28, s * 0.45), r.min + v2(s * 0.45, s * 0.3), b], width, arrow);
    painter.polyline(&[b - v2(s * 0.24, s * 0.16), b, b - v2(s * 0.12, -s * 0.24)], width, arrow);
}

/// Simple vector icon while the real one loads: a folder or a page, at `opacity` (0…1) of the item's own.
fn fallback(painter: &mut Painter, c: &IconCtx, rect: Rect, size: f32, look: Look, opacity: f32) {
    let a = look.opacity * opacity;
    let r = Rect::from_center_size(rect.center(), v2(size, size) * 0.85);
    if look.dir {
        let fill = faded(look.folder.map(RgbExt::to_rgba).unwrap_or(gpui::rgb(0xE8B84A)), a);
        let tab = Rect::from_min_size(r.min + v2(0.0, r.height() * 0.12), v2(r.width() * 0.45, r.height() * 0.2));
        painter.rect(tab, 1.0, fill);
        let body = Rect::from_min_max(r.min + v2(0.0, r.height() * 0.25), r.max - v2(0.0, r.height() * 0.08));
        painter.rect(body, 2.0, fill);
    } else {
        let page = Rect::from_center_size(r.center(), v2(r.width() * 0.72, r.height()));
        painter.stroke(page, 1.0, 1.0, faded(c.palette.text_tertiary, a));
    }
}

/// Cloud state glyph (status column): cloud = online only, check in a circle = on this device,
/// filled circle = always kept on this device.
pub fn cloud_status(painter: &mut Painter, center: V2, item: &FileItem, p: &Palette) {
    let green = gpui::rgb(0x109C3C);
    let radius = 6.0;
    let check = match item.attrs().cloud_state() {
        CloudState::RecallOnOpen | CloudState::OnlineOnly => {
            painter.text(center, Align::Center, "☁", Size::Body, p.text_secondary);
            return;
        }
        CloudState::Pinned => {
            painter.circle_filled(center, radius, green);
            gpui::rgb(0xFFFFFF)
        }
        CloudState::Local => {
            painter.circle_stroke(center, radius, 1.2, green);
            green
        }
    };
    let points = [center + v2(-3.0, 0.2), center + v2(-1.0, 2.2), center + v2(3.0, -2.0)];
    painter.polyline(&points, 1.4, check);
}

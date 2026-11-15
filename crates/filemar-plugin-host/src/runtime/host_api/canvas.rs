//! API 0.9's canvases: what a canvas surface shows – display lists read from the ABI and checked, transforms
//! changed without a new list, the canvas's images.

use super::{HostContext, context, id, optional_id, read, status, text};
use crate::protocol::{Action, CanvasPixels, Contribution, PluginKey, Surface, SurfaceContent};
use filemar_plugin_api::Color;
use filemar_plugin_api::abi::{
    self, CANVAS_COLORS_MAX, CANVAS_IMAGES_MAX, CANVAS_ITEMS_MAX, CANVAS_POINTS_MAX, FmCanvasColor, FmCanvasHit,
    FmCanvasItem, FmColorRef, FmDisplayList, FmImage, FmPoint, FmRect, FmStatus, FmStr, IMAGE_MAX_SIZE,
};
use filemar_plugin_api::canvas::{
    Clip, DisplayList, Element, Font, Hit, Icon, Image, Item, Line, Opacity, Paint, Point, Polygon, Rect, Rectangle,
    Text, TextAlign, ThemeColor, Transform,
};
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::sync::{Mutex, PoisonError};

/// The ids of the images every canvas surface has, by plugin and surface.
type Images = HashMap<(PluginKey, String), HashSet<String>>;

static IMAGES: Mutex<Option<Images>> = Mutex::new(None);

fn images<R>(f: impl FnOnce(&mut Images) -> R) -> R {
    f(IMAGES.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(HashMap::new))
}

/// The surface was registered anew (its images start over).
pub(super) fn forget_images(ctx: &HostContext, surface: &str) {
    images(|all| all.remove(&(ctx.plugin, surface.to_owned())));
}

/// `NOT_FOUND` unless the plugin has a canvas surface `surface`.
fn canvas(ctx: &HostContext, surface: &str) -> Result<(), FmStatus> {
    match ctx.registry().get(surface) {
        Some(Contribution::Surface(Surface { content: SurfaceContent::Canvas { .. }, .. })) => Ok(()),
        _ => Err(FmStatus::NOT_FOUND),
    }
}

/// A finite number.
fn finite(value: f32) -> Result<f32, FmStatus> {
    if value.is_finite() { Ok(value) } else { Err(FmStatus::INVALID_ARGUMENT) }
}

/// A finite number of at least 0.
fn width(value: f32) -> Result<f32, FmStatus> {
    if value.is_finite() && value >= 0.0 { Ok(value) } else { Err(FmStatus::INVALID_ARGUMENT) }
}

fn rect(r: FmRect) -> Result<Rect, FmStatus> {
    Ok(Rect { x: finite(r.x)?, y: finite(r.y)?, width: width(r.width)?, height: width(r.height)? })
}

/// Reads a list's items and colors into the SDK's own type.
struct Reader<'a> {
    ctx: &'a HostContext,
    colors: Vec<Color>,
    points: usize,
}

impl Reader<'_> {
    fn paint(&self, color: FmColorRef) -> Result<Paint, FmStatus> {
        if color == abi::COLOR_NONE {
            return Ok(Paint::None);
        }
        if let Some(theme) = ThemeColor::from_abi(color) {
            return Ok(Paint::Theme(theme));
        }
        let own = color.checked_sub(abi::COLOR_OWN).ok_or(FmStatus::INVALID_ARGUMENT)?;
        let own = self.colors.get(own as usize).ok_or(FmStatus::INVALID_ARGUMENT)?;
        // Alpha 0: the theme's text color.
        Ok(if own.light >> 24 == 0 { Paint::Theme(ThemeColor::Text) } else { Paint::Color(*own) })
    }

    /// # Safety
    /// `points` must point to `count` readable points.
    unsafe fn points(&mut self, points: *const FmPoint, count: usize, least: usize) -> Result<Vec<Point>, FmStatus> {
        self.points += count;
        if count < least || points.is_null() || self.points > CANVAS_POINTS_MAX {
            return Err(FmStatus::INVALID_ARGUMENT);
        }
        // SAFETY: guaranteed by the caller.
        let raw = unsafe { std::slice::from_raw_parts(points, count) };
        raw.iter().map(|p| Ok(Point { x: finite(p.x)?, y: finite(p.y)? })).collect()
    }

    /// # Safety
    /// `element` must point to the struct of `kind`, valid with what it points to.
    unsafe fn element(&mut self, kind: u32, element: *const c_void) -> Result<Element, FmStatus> {
        // SAFETY: forwarded; `read` refuses null and checks `size`.
        unsafe {
            Ok(match kind {
                abi::ITEM_RECT => {
                    let r = read(element.cast::<abi::FmCanvasRect>())?;
                    Element::Rect(Rectangle {
                        rect: rect(r.rect)?,
                        radius: width(r.radius)?,
                        fill: self.paint(r.fill)?,
                        border: self.paint(r.border)?,
                        border_width: width(r.border_width)?,
                    })
                }
                abi::ITEM_LINE => {
                    let l = read(element.cast::<abi::FmCanvasLine>())?;
                    let points = self.points(l.points, l.point_count, 2)?;
                    if width(l.width)? <= 0.0 {
                        return Err(FmStatus::INVALID_ARGUMENT);
                    }
                    Element::Line(Line { points, width: l.width, color: self.paint(l.color)? })
                }
                abi::ITEM_POLYGON => {
                    let p = read(element.cast::<abi::FmCanvasPolygon>())?;
                    Element::Polygon(Polygon {
                        points: self.points(p.points, p.point_count, 3)?,
                        fill: self.paint(p.fill)?,
                        border: self.paint(p.border)?,
                        border_width: width(p.border_width)?,
                    })
                }
                abi::ITEM_TEXT => {
                    let t = read(element.cast::<abi::FmCanvasText>())?;
                    let align = match t.align {
                        abi::TEXT_LEFT => TextAlign::Left,
                        abi::TEXT_CENTER => TextAlign::Center,
                        abi::TEXT_RIGHT => TextAlign::Right,
                        _ => return Err(FmStatus::INVALID_ARGUMENT),
                    };
                    let font = match t.font {
                        abi::FONT_UI => Font::Ui,
                        abi::FONT_MONO => Font::Mono,
                        _ => return Err(FmStatus::INVALID_ARGUMENT),
                    };
                    // One line: what follows a line break is not shown.
                    let line = text(t.text)?.lines().next().unwrap_or("");
                    Element::Text(Text {
                        at: Point { x: finite(t.at.x)?, y: finite(t.at.y)? },
                        text: line.to_owned(),
                        font_size: width(t.font_size)?,
                        align,
                        font,
                        color: self.paint(t.color)?,
                    })
                }
                abi::ITEM_ICON => {
                    let i = read(element.cast::<abi::FmCanvasIcon>())?;
                    let icon = text(i.icon)?;
                    let known =
                        icon.starts_with("filemar:") || (crate::valid_id(icon) && self.ctx.registry().is_icon(icon));
                    if !known {
                        return Err(FmStatus::NOT_FOUND);
                    }
                    Element::Icon(Icon { rect: rect(i.rect)?, icon: icon.to_owned() })
                }
                abi::ITEM_IMAGE => {
                    let i = read(element.cast::<abi::FmCanvasImage>())?;
                    Element::Image(Image { rect: rect(i.rect)?, image: id(i.image)?.to_owned() })
                }
                abi::ITEM_CLIP => {
                    let c = read(element.cast::<abi::FmCanvasClip>())?;
                    Element::Clip(Clip { rect: rect(c.rect)?, count: c.count })
                }
                abi::ITEM_TRANSFORM => {
                    let t = read(element.cast::<abi::FmCanvasTransform>())?;
                    if finite(t.scale)? <= 0.0 {
                        return Err(FmStatus::INVALID_ARGUMENT);
                    }
                    let (dx, dy) = (finite(t.dx)?, finite(t.dy)?);
                    let id = optional_id(t.id)?.to_owned();
                    Element::Transform(Transform { id, dx, dy, scale: t.scale, count: t.count })
                }
                abi::ITEM_OPACITY => {
                    let o = read(element.cast::<abi::FmCanvasOpacity>())?;
                    let opacity = finite(o.opacity)?;
                    if !(0.0..=1.0).contains(&opacity) {
                        return Err(FmStatus::INVALID_ARGUMENT);
                    }
                    Element::Opacity(Opacity { opacity, count: o.count })
                }
                _ => return Err(FmStatus::INVALID_ARGUMENT),
            })
        }
    }
}

/// How many items after an item it covers; 0 for an element that covers none.
fn covers(element: &Element) -> Option<u32> {
    match element {
        Element::Clip(c) => Some(c.count),
        Element::Transform(t) => Some(t.count),
        Element::Opacity(o) => Some(o.count),
        _ => None,
    }
}

/// Reads and checks a display list.
///
/// # Safety
/// `list` must be null or valid with everything it points to.
pub(super) unsafe fn display_list(ctx: &HostContext, list: *const FmDisplayList) -> Result<DisplayList, FmStatus> {
    // SAFETY: forwarded; arrays are walked by their elements' `size`.
    unsafe {
        let l = read(list)?;
        if l.item_count > CANVAS_ITEMS_MAX || l.color_count > CANVAS_COLORS_MAX {
            return Err(FmStatus::INVALID_ARGUMENT);
        }
        let colors = abi::elements::<FmCanvasColor>(l.colors, l.color_count).ok_or(FmStatus::INVALID_ARGUMENT)?;
        let colors = colors.map(|c| Color { light: c.light, dark: c.dark }).collect();
        let mut reader = Reader { ctx, colors, points: 0 };
        let raw = abi::elements::<FmCanvasItem>(l.items, l.item_count).ok_or(FmStatus::INVALID_ARGUMENT)?;
        let mut items = Vec::with_capacity(l.item_count);
        // The ends of the groups around the item being read: a group may not reach past the one around it.
        let mut open: Vec<usize> = Vec::new();
        for (at, item) in raw.enumerate() {
            while open.last().is_some_and(|&end| end < at) {
                open.pop();
            }
            let element = reader.element(item.kind, item.element)?;
            let hit = match item.hit.is_null() {
                true => None,
                false => {
                    let h = read::<FmCanvasHit>(item.hit)?;
                    let tooltip = text(h.tooltip)?.to_owned();
                    Some(Hit { id: h.id, target: text(h.target)?.to_owned(), tooltip })
                }
            };
            if let Some(count) = covers(&element) {
                let end = at + count as usize;
                if end >= l.item_count || open.last().is_some_and(|&outer| end > outer) || hit.is_some() {
                    return Err(FmStatus::INVALID_ARGUMENT);
                }
                open.push(end);
            }
            items.push(Item { element, hit });
        }
        let background = reader.paint(l.background)?;
        Ok(DisplayList { background, items })
    }
}

pub(super) unsafe extern "C" fn canvas_present(
    host: *mut c_void,
    surface: FmStr,
    window: FmStr,
    list: *const FmDisplayList,
) -> FmStatus {
    // SAFETY: our pointer, borrowed strings and a list valid for the call (ABI contract).
    status(unsafe {
        (|| {
            let (ctx, surface, window) = (context(host), id(surface)?, text(window)?);
            canvas(ctx, surface)?;
            let list = Box::new(display_list(ctx, list)?);
            ctx.act(Action::CanvasPresent { surface: surface.to_owned(), window: window.to_owned(), list });
            Ok(())
        })()
    })
}

pub(super) unsafe extern "C" fn canvas_transform(
    host: *mut c_void,
    surface: FmStr,
    window: FmStr,
    transform: FmStr,
    dx: f32,
    dy: f32,
    scale: f32,
) -> FmStatus {
    // SAFETY: our pointer and borrowed strings (ABI contract).
    status(unsafe {
        (|| {
            let (ctx, surface, window, transform) = (context(host), id(surface)?, text(window)?, id(transform)?);
            canvas(ctx, surface)?;
            if !(finite(dx).is_ok() && finite(dy).is_ok() && finite(scale)? > 0.0) {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            let (surface, window, transform) = (surface.to_owned(), window.to_owned(), transform.to_owned());
            ctx.act(Action::CanvasTransform { surface, window, transform, dx, dy, scale });
            Ok(())
        })()
    })
}

pub(super) unsafe extern "C" fn canvas_image(
    host: *mut c_void,
    surface: FmStr,
    image: FmStr,
    data: *const FmImage,
) -> FmStatus {
    // SAFETY: our pointer, borrowed strings and an image valid for the call (ABI contract).
    status(unsafe {
        (|| {
            let (ctx, surface, image) = (context(host), id(surface)?, id(image)?);
            canvas(ctx, surface)?;
            let key = (ctx.plugin, surface.to_owned());
            let pixels = match data.is_null() {
                true => {
                    images(|all| all.get_mut(&key).map(|ids| ids.remove(image)));
                    None
                }
                false => {
                    let d = read(data)?;
                    let sizes = 1..=IMAGE_MAX_SIZE;
                    if !sizes.contains(&d.width) || !sizes.contains(&d.height) || d.rgba.is_null() {
                        return Err(FmStatus::INVALID_ARGUMENT);
                    }
                    let room = images(|all| {
                        let ids = all.entry(key).or_default();
                        let room = ids.contains(image) || ids.len() < CANVAS_IMAGES_MAX;
                        if room {
                            ids.insert(image.to_owned());
                        }
                        room
                    });
                    if !room {
                        return Err(FmStatus::INVALID_ARGUMENT);
                    }
                    let len = d.width as usize * d.height as usize * 4;
                    let rgba = std::slice::from_raw_parts(d.rgba, len).to_vec();
                    Some(CanvasPixels { width: d.width, height: d.height, rgba: rgba.into() })
                }
            };
            ctx.act(Action::CanvasImage { surface: surface.to_owned(), image: image.to_owned(), pixels });
            Ok(())
        })()
    })
}

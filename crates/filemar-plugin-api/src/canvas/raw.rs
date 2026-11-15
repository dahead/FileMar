//! A display list in its ABI form ([`abi::FmDisplayList`]): every element in a vector of its kind, the items
//! pointing at them, the plugin's colors in a palette.

use super::*;
use crate::abi::{FmCanvasColor, FmCanvasHit, FmCanvasItem, FmDisplayList, FmPoint, FmStr};
use std::collections::HashMap;
use std::ffi::c_void;

impl DisplayList {
    /// Hands the list as its ABI form to `f`.
    pub(crate) fn with_abi<R>(&self, f: impl FnOnce(&FmDisplayList) -> R) -> R {
        let mut raw = RawList::default();
        let background = raw.color(self.background);
        // First every element in the vector of its kind, then the items pointing at them: the vectors do not move
        // any more.
        let kinds: Vec<(u32, usize)> = self.items.iter().map(|item| raw.element(&item.element)).collect();
        let hits: Vec<Option<FmCanvasHit>> = self.items.iter().map(|item| item.hit.as_ref().map(hit)).collect();
        let items: Vec<FmCanvasItem> = kinds
            .iter()
            .zip(&hits)
            .map(|(&(kind, at), hit)| FmCanvasItem {
                size: size_of::<FmCanvasItem>(),
                kind,
                element: raw.pointer(kind, at),
                hit: hit.as_ref().map_or(std::ptr::null(), |h| h as *const FmCanvasHit),
            })
            .collect();
        f(&FmDisplayList {
            size: size_of::<FmDisplayList>(),
            items: items.as_ptr(),
            item_count: items.len(),
            colors: raw.colors.as_ptr(),
            color_count: raw.colors.len(),
            background,
        })
    }
}

fn hit(hit: &Hit) -> FmCanvasHit {
    FmCanvasHit {
        size: size_of::<FmCanvasHit>(),
        id: hit.id,
        target: FmStr::new(&hit.target),
        tooltip: FmStr::new(&hit.tooltip),
    }
}

fn points(points: &[Point]) -> *const FmPoint {
    // `Point` has the layout of `FmPoint`.
    points.as_ptr().cast::<FmPoint>()
}

/// The ABI structs of a list's elements, one vector per kind, and its palette.
#[derive(Default)]
struct RawList {
    rects: Vec<abi::FmCanvasRect>,
    lines: Vec<abi::FmCanvasLine>,
    polygons: Vec<abi::FmCanvasPolygon>,
    texts: Vec<abi::FmCanvasText>,
    icons: Vec<abi::FmCanvasIcon>,
    images: Vec<abi::FmCanvasImage>,
    clips: Vec<abi::FmCanvasClip>,
    transforms: Vec<abi::FmCanvasTransform>,
    opacities: Vec<abi::FmCanvasOpacity>,
    colors: Vec<FmCanvasColor>,
    known: HashMap<(u32, u32), FmColorRef>,
}

impl RawList {
    fn color(&mut self, paint: Paint) -> FmColorRef {
        match paint {
            Paint::None => abi::COLOR_NONE,
            Paint::Theme(theme) => theme.to_abi(),
            Paint::Color(c) if c.light >> 24 == 0 => abi::COLOR_TEXT,
            Paint::Color(c) => *self.known.entry((c.light, c.dark)).or_insert_with(|| {
                self.colors.push(FmCanvasColor { size: size_of::<FmCanvasColor>(), light: c.light, dark: c.dark });
                abi::COLOR_OWN + u32::try_from(self.colors.len() - 1).unwrap_or(0)
            }),
        }
    }

    /// Adds the ABI struct of `element`: its kind and its index in the vector of that kind.
    fn element(&mut self, element: &Element) -> (u32, usize) {
        macro_rules! add {
            ($vec:ident, $kind:expr, $raw:expr) => {{
                let raw = $raw;
                self.$vec.push(raw);
                ($kind, self.$vec.len() - 1)
            }};
        }
        match element {
            Element::Rect(r) => add!(
                rects,
                abi::ITEM_RECT,
                abi::FmCanvasRect {
                    size: size_of::<abi::FmCanvasRect>(),
                    rect: r.rect.to_abi(),
                    radius: r.radius,
                    fill: self.color(r.fill),
                    border: self.color(r.border),
                    border_width: r.border_width,
                }
            ),
            Element::Line(l) => add!(
                lines,
                abi::ITEM_LINE,
                abi::FmCanvasLine {
                    size: size_of::<abi::FmCanvasLine>(),
                    points: points(&l.points),
                    point_count: l.points.len(),
                    width: l.width,
                    color: self.color(l.color),
                }
            ),
            Element::Polygon(p) => add!(
                polygons,
                abi::ITEM_POLYGON,
                abi::FmCanvasPolygon {
                    size: size_of::<abi::FmCanvasPolygon>(),
                    points: points(&p.points),
                    point_count: p.points.len(),
                    fill: self.color(p.fill),
                    border: self.color(p.border),
                    border_width: p.border_width,
                }
            ),
            Element::Text(t) => add!(
                texts,
                abi::ITEM_TEXT,
                abi::FmCanvasText {
                    size: size_of::<abi::FmCanvasText>(),
                    at: FmPoint { x: t.at.x, y: t.at.y },
                    text: FmStr::new(&t.text),
                    font_size: t.font_size,
                    align: match t.align {
                        TextAlign::Left => abi::TEXT_LEFT,
                        TextAlign::Center => abi::TEXT_CENTER,
                        TextAlign::Right => abi::TEXT_RIGHT,
                    },
                    font: match t.font {
                        Font::Ui => abi::FONT_UI,
                        Font::Mono => abi::FONT_MONO,
                    },
                    color: self.color(t.color),
                }
            ),
            Element::Icon(i) => add!(
                icons,
                abi::ITEM_ICON,
                abi::FmCanvasIcon {
                    size: size_of::<abi::FmCanvasIcon>(),
                    rect: i.rect.to_abi(),
                    icon: FmStr::new(&i.icon),
                }
            ),
            Element::Image(i) => add!(
                images,
                abi::ITEM_IMAGE,
                abi::FmCanvasImage {
                    size: size_of::<abi::FmCanvasImage>(),
                    rect: i.rect.to_abi(),
                    image: FmStr::new(&i.image),
                }
            ),
            Element::Clip(c) => add!(
                clips,
                abi::ITEM_CLIP,
                abi::FmCanvasClip { size: size_of::<abi::FmCanvasClip>(), rect: c.rect.to_abi(), count: c.count }
            ),
            Element::Transform(t) => add!(
                transforms,
                abi::ITEM_TRANSFORM,
                abi::FmCanvasTransform {
                    size: size_of::<abi::FmCanvasTransform>(),
                    id: FmStr::new(&t.id),
                    dx: t.dx,
                    dy: t.dy,
                    scale: t.scale,
                    count: t.count,
                }
            ),
            Element::Opacity(o) => add!(
                opacities,
                abi::ITEM_OPACITY,
                abi::FmCanvasOpacity { size: size_of::<abi::FmCanvasOpacity>(), opacity: o.opacity, count: o.count }
            ),
        }
    }

    fn pointer(&self, kind: u32, at: usize) -> *const c_void {
        fn of<T>(v: &[T], at: usize) -> *const c_void {
            (&raw const v[at]).cast()
        }
        match kind {
            abi::ITEM_RECT => of(&self.rects, at),
            abi::ITEM_LINE => of(&self.lines, at),
            abi::ITEM_POLYGON => of(&self.polygons, at),
            abi::ITEM_TEXT => of(&self.texts, at),
            abi::ITEM_ICON => of(&self.icons, at),
            abi::ITEM_IMAGE => of(&self.images, at),
            abi::ITEM_CLIP => of(&self.clips, at),
            abi::ITEM_TRANSFORM => of(&self.transforms, at),
            _ => of(&self.opacities, at),
        }
    }
}

//! maynard: sheets in a frame, and the way of positions between the window and them.

use std::{
    cell::{Cell, Ref, RefCell},
    fmt,
    ops::Range,
    rc::Rc,
    sync::Arc,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use glam::Vec2;

use super::{Camera, Face, Hit, Ray, Sheet, Space};
use crate::{
    App, Bounds, ClipboardItem, DevicePixels, InputHandler, Pixels, Point, Scene, Size,
    UTF16Selection, Window, point, px,
};

/// A space as it is seen in a part of the window.
pub(crate) struct Sight {
    bounds: Bounds<Pixels>,
    /// The part of the bounds that is visible.
    visible: Bounds<Pixels>,
    space: Arc<Space>,
    camera: Camera,
    /// What was found last: every hitbox and listener of a sheet asks for the same position.
    last: Cell<Option<(Point<Pixels>, Option<Hit>)>>,
}

impl Sight {
    pub(crate) fn new(
        bounds: Bounds<Pixels>,
        visible: Bounds<Pixels>,
        space: Arc<Space>,
        camera: Camera,
    ) -> Self {
        Self {
            bounds,
            visible: bounds.intersect(&visible),
            space,
            camera,
            last: Cell::new(None),
        }
    }

    fn aspect(&self) -> f32 {
        self.bounds.size.width / self.bounds.size.height
    }

    fn ray(&self, position: Point<Pixels>) -> Ray {
        let offset = position - self.bounds.origin;
        let at = Vec2::new(
            offset.x / self.bounds.size.width * 2. - 1.,
            1. - offset.y / self.bounds.size.height * 2.,
        );
        self.camera.ray(at, self.aspect())
    }

    fn hit(&self, position: Point<Pixels>) -> Option<Hit> {
        if let Some((last_position, hit)) = self.last.get()
            && last_position == position
        {
            return hit;
        }
        let hit = self
            .visible
            .contains(&position)
            .then(|| self.space.hit(self.ray(position)))
            .flatten();
        self.last.set(Some((position, hit)));
        hit
    }
}

/// A [`Sheet`] on its object in a frame, with what is painted on it.
pub struct LaidSheet {
    sheet: Sheet,
    sight: Rc<Sight>,
    object: usize,
    face: Face,
    resolution: Size<DevicePixels>,
    scene: RefCell<Scene>,
    /// Which state of the scene this is; there is none until it is finished.
    revision: Cell<Option<u64>>,
}

impl fmt::Debug for LaidSheet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LaidSheet")
            .field("sheet", &self.sheet)
            .field("object", &self.object)
            .finish_non_exhaustive()
    }
}

fn next_revision() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

impl LaidSheet {
    /// Lays `sheet` on the object of the space that shows it; there is no laid sheet if none does.
    pub(crate) fn new(sheet: Sheet, sight: &Rc<Sight>, scale_factor: f32) -> Option<Self> {
        let objects = sight.space.objects();
        let object = objects
            .iter()
            .position(|object| object.sheet().is_some_and(|shown| shown.id == sheet.id))?;
        Some(Self {
            sheet,
            sight: Rc::clone(sight),
            object,
            face: Face::of(&objects[object])?,
            resolution: sheet.size.map(|length| {
                DevicePixels((f32::from(length) * scale_factor).round().max(1.) as i32)
            }),
            scene: RefCell::default(),
            revision: Cell::new(None),
        })
    }

    /// The sheet.
    pub fn sheet(&self) -> Sheet {
        self.sheet
    }

    /// How many pixels its picture has.
    pub fn resolution(&self) -> Size<DevicePixels> {
        self.resolution
    }

    /// What is painted on it.
    pub fn scene(&self) -> Ref<'_, Scene> {
        self.scene.borrow()
    }

    /// Differs whenever the scene may look different.
    pub fn revision(&self) -> Option<u64> {
        self.revision.get()
    }

    /// Exchanges what is painted on the sheet with `scene`.
    pub(crate) fn swap_scene(&self, scene: &mut Scene) {
        std::mem::swap(scene, &mut *self.scene.borrow_mut());
    }

    /// Ends painting. A sheet a cached view brings along from an earlier frame is finished already.
    pub(crate) fn finish(&self) {
        if self.revision.get().is_none() {
            self.scene.borrow_mut().finish();
            self.revision.set(Some(next_revision()));
        }
    }

    pub(crate) fn animation_frame_interval(&self) -> Option<Duration> {
        self.scene.borrow().animation_frame_interval()
    }

    pub(crate) fn advance_animations(&self, elapsed: Duration) {
        let mut scene = self.scene.borrow_mut();
        if scene.animation_frame_interval().is_some() {
            scene.advance_animations(elapsed);
            self.revision.set(Some(next_revision()));
        }
    }

    fn bounds(&self) -> Bounds<Pixels> {
        Bounds::new(Point::default(), self.sheet.size)
    }

    /// Whether the sheet is what is seen at `position` in the window, and nothing in front of it.
    pub(crate) fn is_seen_at(&self, position: Point<Pixels>) -> bool {
        self.sight
            .hit(position)
            .is_some_and(|hit| hit.object == self.object)
            && self.bounds().contains(&self.position_on(position))
    }

    /// The position on the sheet of a position in the window. Outside of the sheet it goes on in
    /// the sheet's plane, so that dragging across the edge works.
    pub(crate) fn position_on(&self, position: Point<Pixels>) -> Point<Pixels> {
        let uv = self.face.meet(self.sight.ray(position));
        point(self.sheet.size.width * uv.x, self.sheet.size.height * uv.y)
    }

    /// The position in the window of a position on the sheet; there is none behind the viewer.
    pub(crate) fn position_in_window(&self, position: Point<Pixels>) -> Option<Point<Pixels>> {
        let uv = Vec2::new(
            position.x / self.sheet.size.width,
            position.y / self.sheet.size.height,
        );
        let sight = &self.sight;
        let at = sight.camera.seen_at(self.face.place(uv), sight.aspect())?;
        let size = sight.bounds.size;
        Some(
            sight.bounds.origin
                + point(
                    size.width * ((at.x + 1.) / 2.),
                    size.height * ((1. - at.y) / 2.),
                ),
        )
    }

    /// The smallest bounds in the window around `bounds` on the sheet.
    fn bounds_in_window(&self, bounds: Bounds<Pixels>) -> Option<Bounds<Pixels>> {
        let corners = [
            bounds.origin,
            bounds.top_right(),
            bounds.bottom_left(),
            bounds.bottom_right(),
        ];
        let mut around: Option<Bounds<Pixels>> = None;
        for corner in corners {
            let seen = Bounds::new(self.position_in_window(corner)?, Size::new(px(0.), px(0.)));
            around = Some(around.map_or(seen, |around| around.union(&seen)));
        }
        around
    }
}

/// The input handler of a text field on a sheet: the platform asks and answers in the window's
/// positions, for example to place the input method's list next to the caret.
pub(crate) struct SheetInput<H> {
    pub(crate) sheet: Rc<LaidSheet>,
    pub(crate) field: H,
}

impl<H: InputHandler> SheetInput<H> {
    fn ask<R>(&mut self, window: &mut Window, ask: impl FnOnce(&mut H, &mut Window) -> R) -> R {
        let field = &mut self.field;
        window.with_sheet(Some(Rc::clone(&self.sheet)), |window| ask(field, window))
    }
}

impl<H: InputHandler> InputHandler for SheetInput<H> {
    fn selected_text_range(
        &mut self,
        ignore_disabled_input: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<UTF16Selection> {
        self.ask(window, |field, window| {
            field.selected_text_range(ignore_disabled_input, window, cx)
        })
    }

    fn marked_text_range(&mut self, window: &mut Window, cx: &mut App) -> Option<Range<usize>> {
        self.ask(window, |field, window| field.marked_text_range(window, cx))
    }

    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<String> {
        self.ask(window, |field, window| {
            field.text_for_range(range_utf16, adjusted_range, window, cx)
        })
    }

    fn replace_text_in_range(
        &mut self,
        replacement_range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.ask(window, |field, window| {
            field.replace_text_in_range(replacement_range, text, window, cx)
        });
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.ask(window, |field, window| {
            field.replace_and_mark_text_in_range(
                range_utf16,
                new_text,
                new_selected_range,
                window,
                cx,
            )
        });
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut App) {
        self.ask(window, |field, window| field.unmark_text(window, cx));
    }

    fn paste(&mut self, item: ClipboardItem, window: &mut Window, cx: &mut App) {
        self.ask(window, |field, window| field.paste(item, window, cx));
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Bounds<Pixels>> {
        let bounds = self.ask(window, |field, window| {
            field.bounds_for_range(range_utf16, window, cx)
        })?;
        self.sheet.bounds_in_window(bounds)
    }

    fn selection_bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<Bounds<Pixels>> {
        self.ask(window, |field, window| {
            field.selection_bounds_for_range(range_utf16, window, cx)
        })
        .into_iter()
        .filter_map(|bounds| self.sheet.bounds_in_window(bounds))
        .collect()
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<usize> {
        let position = self.sheet.position_on(point);
        self.ask(window, |field, window| {
            field.character_index_for_point(position, window, cx)
        })
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.ask(window, |field, window| {
            field.set_selected_text_range(range_utf16, window, cx)
        });
    }

    fn element_bounds(&mut self, window: &mut Window, cx: &mut App) -> Option<Bounds<Pixels>> {
        let bounds = self.ask(window, |field, window| field.element_bounds(window, cx))?;
        self.sheet.bounds_in_window(bounds)
    }

    fn text_length_utf16(&mut self, window: &mut Window, cx: &mut App) -> Option<usize> {
        self.ask(window, |field, window| field.text_length_utf16(window, cx))
    }

    fn apple_press_and_hold_enabled(&mut self) -> bool {
        self.field.apple_press_and_hold_enabled()
    }

    fn accepts_text_input(&mut self, window: &mut Window, cx: &mut App) -> bool {
        self.ask(window, |field, window| field.accepts_text_input(window, cx))
    }

    fn text_input_editable_range(
        &mut self,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Range<usize>> {
        self.ask(window, |field, window| {
            field.text_input_editable_range(window, cx)
        })
    }

    fn prefers_ime_for_printable_keys(&mut self, window: &mut Window, cx: &mut App) -> bool {
        self.ask(window, |field, window| {
            field.prefers_ime_for_printable_keys(window, cx)
        })
    }
}

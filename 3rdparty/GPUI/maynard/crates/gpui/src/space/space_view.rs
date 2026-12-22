//! maynard: the element that shows a space.

use std::{rc::Rc, sync::Arc};

use refineable::Refineable as _;

use super::{Camera, LaidSheet, Pace, Sheet, Sight, Space};
use crate::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement,
    LayoutId, Pixels, Point, Style, StyleRefinement, Styled, Window,
};

/// An element that shows `space` as seen by `camera`, filling its bounds. Where no object is, what
/// lies behind the element stays visible.
pub fn space_view(space: Arc<Space>, camera: Camera) -> SpaceView {
    SpaceView {
        space,
        camera,
        pace: Pace::default(),
        sheets: Vec::new(),
        style: StyleRefinement::default(),
    }
}

/// See [`space_view`].
pub struct SpaceView {
    space: Arc<Space>,
    camera: Camera,
    pace: Pace,
    sheets: Vec<(Sheet, AnyElement)>,
    style: StyleRefinement,
}

impl SpaceView {
    /// Tells whether the picture moves; without this it counts as still. A large picture is less
    /// sharp while it moves, so the last frame of a movement has to be a still one.
    pub fn pace(mut self, pace: Pace) -> Self {
        self.pace = pace;
        self
    }

    /// Lays `content` on the object whose material shows `sheet`. The content is laid out in the
    /// sheet's size and is used like any other element: with the mouse where nothing stands in
    /// front of it, and with the keyboard. Popups opened on it stay on it.
    ///
    /// Nothing of a sheet without an object is drawn. A space shown on a sheet stays invisible.
    pub fn sheet(mut self, sheet: Sheet, content: impl IntoElement) -> Self {
        self.sheets.push((sheet, content.into_any_element()));
        self
    }
}

impl Styled for SpaceView {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl Element for SpaceView {
    type RequestLayoutState = Style;
    type PrepaintState = Vec<(Rc<LaidSheet>, AnyElement)>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Style) {
        let mut style = Style::default();
        style.refine(&self.style);
        (window.request_layout(style.clone(), [], cx), style)
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _style: &mut Style,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        if self.sheets.is_empty() || bounds.is_empty() || window.sheet().is_some() {
            return Vec::new();
        }
        let sight = Rc::new(Sight::new(
            bounds,
            window.content_mask().bounds,
            Arc::clone(&self.space),
            self.camera,
        ));
        let scale_factor = window.scale_factor();
        std::mem::take(&mut self.sheets)
            .into_iter()
            .filter_map(|(sheet, mut content)| {
                let laid = Rc::new(LaidSheet::new(sheet, &sight, scale_factor)?);
                window.draw_on_sheet(Some(&laid), |window| {
                    window.with_id(sheet_element_id(sheet), |window| {
                        content.prepaint_as_root(Point::default(), sheet.size().into(), window, cx);
                    });
                });
                Some((laid, content))
            })
            .collect()
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        style: &mut Style,
        sheets: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        style.paint(bounds, window, cx, |window, cx| {
            let laid = sheets.iter().map(|(laid, _)| Rc::clone(laid)).collect();
            window.paint_space(
                bounds,
                Arc::clone(&self.space),
                self.camera,
                self.pace,
                laid,
            );
            for (laid, content) in sheets {
                window.draw_on_sheet(Some(laid), |window| {
                    window.with_id(sheet_element_id(laid.sheet()), |window| {
                        content.paint(window, cx);
                    });
                });
            }
        });
    }
}

fn sheet_element_id(sheet: Sheet) -> ElementId {
    ElementId::NamedInteger("sheet".into(), sheet.id().0)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use glam::{Affine3A, Vec3};

    use super::*;
    use crate::{
        AppContext as _, Context, InteractiveElement as _, Modifiers, MouseButton, MouseDownEvent,
        MouseMoveEvent, ParentElement as _, Render, StatefulInteractiveElement as _,
        TestAppContext, VisualTestContext, deferred, div, point, px, size,
        space::{Lighting, LinearRgb, Material, Mesh, Object, Picture, Surroundings},
    };

    const SHEET: crate::Size<Pixels> = size(px(400.), px(200.));

    /// A turned sheet, and in front of its right part a board that covers it.
    struct Room {
        space: Arc<Space>,
        camera: Camera,
        sheet: Sheet,
        /// What the sheet's elements were told, with the position on the sheet.
        heard: Rc<RefCell<Vec<(&'static str, Point<Pixels>)>>>,
    }

    impl Room {
        fn new() -> Self {
            let sheet = Sheet::new(SHEET).unwrap();
            let material = Material::matte(LinearRgb::WHITE);
            let turned = Affine3A::from_rotation_y(0.5);
            let screen = Object {
                mesh: Mesh::rectangle(2., 1.).unwrap(),
                material: Material {
                    picture: Some(Picture::Sheet(sheet)),
                    ..material.clone()
                },
                placement: turned,
            };
            let board = Object {
                mesh: Mesh::rectangle(0.5, 1.).unwrap(),
                material,
                placement: turned * Affine3A::from_translation(Vec3::new(0.75, 0., 0.05)),
            };
            let light = LinearRgb::WHITE;
            let surroundings = Surroundings {
                above: light,
                around: light,
                below: light,
            };
            Self {
                space: Arc::new(Space::new(
                    vec![screen, board],
                    Lighting::new(None, surroundings, vec![]).unwrap(),
                )),
                camera: Camera::new(Vec3::new(0.2, 0.3, 3.), Vec3::ZERO, 0.8).unwrap(),
                sheet,
                heard: Rc::default(),
            }
        }

        /// Where in the window a position on the sheet is seen.
        fn in_window(&self, position: Point<Pixels>) -> Point<Pixels> {
            let window = Bounds::new(Point::default(), size(px(800.), px(600.)));
            let sight = Rc::new(Sight::new(
                window,
                window,
                Arc::clone(&self.space),
                self.camera,
            ));
            let laid = LaidSheet::new(self.sheet, &sight, 1.).unwrap();
            let seen = laid.position_in_window(position).unwrap();
            let back = laid.position_on(seen) - position;
            assert!(back.x.abs() < px(0.1) && back.y.abs() < px(0.1));
            seen
        }
    }

    impl Render for Room {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let hear = |name| {
                let heard = Rc::clone(&self.heard);
                move |position| heard.borrow_mut().push((name, position))
            };
            let button = |name| {
                let hear = hear(name);
                div()
                    .absolute()
                    .size(px(50.))
                    .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, _, _| {
                        hear(event.position)
                    })
            };
            let moved = hear("moved");
            let content = div()
                .size_full()
                .on_mouse_move(move |event: &MouseMoveEvent, window, _| {
                    assert_eq!(event.position, window.mouse_position());
                    assert_eq!(window.viewport_size(), SHEET);
                    moved(event.position)
                })
                .child(button("button").left(px(20.)).top(px(30.)))
                .child(
                    div()
                        .id("hinted")
                        .absolute()
                        .left(px(20.))
                        .top(px(100.))
                        .size(px(50.))
                        .tooltip(|_, cx| cx.new(|_| Hint).into()),
                )
                .child(button("covered").left(px(340.)).top(px(30.)))
                .child(deferred(
                    button("popup").left(px(100.)).top(px(100.)).occlude(),
                ));
            space_view(Arc::clone(&self.space), self.camera)
                .size_full()
                .sheet(self.sheet, content)
        }
    }

    struct Hint;

    impl Render for Hint {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size(px(20.)).bg(crate::red())
        }
    }

    fn room(cx: &mut TestAppContext) -> (crate::Entity<Room>, VisualTestContext) {
        let window = cx.open_window(size(px(800.), px(600.)), |_, _| Room::new());
        let room = window.root(cx).unwrap();
        let cx = VisualTestContext::from_window(window.into(), cx);
        cx.run_until_parked();
        (room, cx)
    }

    #[crate::test]
    fn a_press_reaches_what_is_seen_on_the_sheet(cx: &mut TestAppContext) {
        let (room, mut cx) = room(cx);
        let mut heard_at = |x: f32, y: f32| {
            let at = room.read_with(&cx, |room, _| room.in_window(point(px(x), px(y))));
            room.read_with(&cx, |room, _| room.heard.borrow_mut().clear());
            cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
            cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
            room.read_with(&cx, |room, _| {
                room.heard
                    .borrow()
                    .iter()
                    .map(|(name, position)| {
                        let off = *position - point(px(x), px(y));
                        assert!(off.x.abs() < px(0.1) && off.y.abs() < px(0.1));
                        *name
                    })
                    .collect::<Vec<_>>()
            })
        };
        assert_eq!(heard_at(45., 55.), ["button"]);
        assert_eq!(heard_at(125., 125.), ["popup"]);
        assert!(heard_at(200., 60.).is_empty());
        // The board stands in front of this one.
        assert!(heard_at(365., 55.).is_empty());
        assert!(heard_at(-20., 55.).is_empty());
    }

    #[crate::test]
    fn a_tooltip_is_shown_on_the_sheet(cx: &mut TestAppContext) {
        let (room, mut cx) = room(cx);
        let hover = |x: f32, y: f32, cx: &mut VisualTestContext| {
            let at = room.read_with(cx, |room, _| room.in_window(point(px(x), px(y))));
            cx.simulate_mouse_move(at, None, Modifiers::none());
            cx.executor()
                .advance_clock(std::time::Duration::from_secs(1));
            cx.run_until_parked();
            cx.update(|window, _| {
                let on_sheet = window.rendered_frame.scene.spaces[0].sheets[0]
                    .scene()
                    .quads
                    .len();
                (on_sheet, window.rendered_frame.scene.quads.len())
            })
        };
        assert_eq!(hover(200., 60., &mut cx), (0, 0));
        assert_eq!(hover(45., 125., &mut cx), (1, 0));
        assert_eq!(hover(200., 60., &mut cx), (0, 0));
    }

    #[crate::test]
    fn elements_are_painted_into_the_sheets_scene(cx: &mut TestAppContext) {
        let (_, mut cx) = room(cx);
        cx.update(|window, _| {
            let [space] = window.rendered_frame.scene.spaces.as_slice() else {
                panic!("the window shows one space");
            };
            let [sheet] = space.sheets.as_slice() else {
                panic!("the space has one sheet");
            };
            assert!(sheet.revision().is_some());
            assert!(sheet.scene().is_painted_like(&sheet.scene()));
        });
    }

    #[crate::test]
    fn a_sheet_without_an_object_is_not_drawn(cx: &mut TestAppContext) {
        let (room, mut cx) = room(cx);
        room.update(&mut cx, |room, cx| {
            room.sheet = Sheet::new(SHEET).unwrap();
            cx.notify();
        });
        cx.run_until_parked();
        cx.update(|window, _| {
            assert!(window.rendered_frame.scene.spaces[0].sheets.is_empty());
        });
    }
}

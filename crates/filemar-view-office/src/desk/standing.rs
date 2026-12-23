//! Where in the room things stand and hang ([`placement`]), and which place on their base is seen ([`seen_place`]).

use crate::model::{Arrangement, Base, Furnishing};
use gpui::space::Ray;
use gpui::space::glam::{Affine3A, Vec2, Vec3};

/// The height of the table top.
pub(crate) const TABLE: f32 = 0.74;
/// The height of the ceiling, from which places on the wall are measured.
const CEILING: f32 = 2.65;

/// Moves `thing` from the origin, around which its model is made, to where it is.
pub(crate) fn placement(thing: Furnishing, arrangement: &Arrangement) -> Affine3A {
    let place = arrangement.of(thing);
    let at = match thing.base() {
        Base::Table => Vec3::new(place.x(), TABLE, place.z()),
        Base::Floor => Vec3::new(place.x(), 0.0, place.z()),
        Base::Wall => Vec3::new(place.x(), CEILING - place.z(), 0.0),
    };
    Affine3A::from_translation(at) * Affine3A::from_rotation_y(place.heading().radians())
}

/// Moves a thing from where it stands in a new office to the origin, for models made in their place in the room.
pub(crate) fn from_home(thing: Furnishing) -> Affine3A {
    placement(thing, &Arrangement::default()).inverse()
}

/// `ray` as it is seen from a thing with `placement`.
pub(crate) fn seen_from(ray: Ray, placement: Affine3A) -> Ray {
    let back = placement.inverse();
    Ray { origin: back.transform_point3(ray.origin), direction: back.transform_vector3(ray.direction) }
}

/// Where `sight` meets `base`, also beside it: x and z of a place there.
pub(crate) fn seen_place(base: Base, sight: Ray) -> Option<Vec2> {
    let far = match base {
        Base::Table => (TABLE - sight.origin.y) / sight.direction.y,
        Base::Floor => -sight.origin.y / sight.direction.y,
        Base::Wall => -sight.origin.z / sight.direction.z,
    };
    let at = sight.origin + sight.direction * far;
    let place = match base {
        Base::Table | Base::Floor => Vec2::new(at.x, at.z),
        Base::Wall => Vec2::new(at.x, CEILING - at.y),
    };
    (far > 0.0 && far.is_finite()).then_some(place)
}

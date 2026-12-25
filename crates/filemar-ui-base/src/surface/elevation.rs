//! How high something hovers above the window's ground.

/// A height above the ground, one of the steps below: what lies on what, and how far apart. A material derives
/// shadows from it.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Elevation(f32);

impl Elevation {
    /// On the ground itself, or sunk into what it lies on.
    pub const GROUND: Elevation = Elevation(0.0);
    /// Bars and panels, and a control pressed down.
    pub const PANEL: Elevation = Elevation(1.0);
    /// A control at rest.
    pub const CONTROL: Elevation = Elevation(2.0);
    /// A control under the pointer.
    pub const RAISED: Elevation = Elevation(3.0);
    /// The tab in front of the others.
    pub const FRONT: Elevation = Elevation(4.0);
    /// What lies over the interface without blocking it: cards, tooltips.
    pub const CARD: Elevation = Elevation(8.0);
    /// What lies over everything: menus, dialogs.
    pub const OVERLAY: Elevation = Elevation(12.0);

    /// The highest anything hovers in points: more would tear its shadow off.
    const MAX_POINTS: f32 = 9.0;

    /// This height in points when everything is raised by `factor`.
    pub fn points(self, factor: f32) -> f32 {
        (self.0 * factor).min(Self::MAX_POINTS)
    }
}

//! The states of the views, one field each; the drawn views' states are made on the first change: a tab that never showed a view holds
//! none of its state, and a view that was left keeps its state, so switching back needs no new scan.

use std::ops::{Deref, DerefMut};

/// A view's state, boxed and made on the first change; until then it reads as the empty state.
pub(super) struct Lazy<T: Empty>(Option<Box<T>>);

impl<T: Empty> Default for Lazy<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T: Empty> Lazy<T> {
    /// The state, if it was made.
    pub(super) fn made_mut(&mut self) -> Option<&mut T> {
        self.0.as_deref_mut()
    }
}

impl<T: Empty> Deref for Lazy<T> {
    type Target = T;

    fn deref(&self) -> &T {
        match self.0.as_deref() {
            Some(state) => state,
            None => T::empty(),
        }
    }
}

impl<T: Empty> DerefMut for Lazy<T> {
    fn deref_mut(&mut self) -> &mut T {
        self.0.get_or_insert_with(Box::default)
    }
}

/// A view state's empty value, shared for reading (the list lives on the UI thread; the states have no interior
/// mutability, so reading it is reading a new state).
pub(super) trait Empty: Default + 'static {
    fn empty() -> &'static Self;
}

macro_rules! empty {
    ($($t:ty),*) => {$(
        impl Empty for $t {
            fn empty() -> &'static Self {
                thread_local!(static EMPTY: &'static $t = Box::leak(Box::default()));
                EMPTY.with(|e| *e)
            }
        }
    )*};
}

empty!(
    super::scape::Scape,
    super::timeline::Timeline,
    super::metro::Metro,
    super::fps::Fps,
    super::plat::Plat,
    super::space::Space,
    super::calendar::Calendar,
    super::library::Library
);

/// The state of the details, list, tiles and icon views: always there, as they are the usual views.
#[derive(Default)]
pub(super) struct ClassicState {
    /// The details view's column header (metro's departure board shows its columns too).
    pub(crate) header: super::columns::HeaderState,
}

#[derive(Default)]
pub(super) struct ViewStates {
    /// The classic views' state.
    pub(crate) classic: ClassicState,
    /// The 3D landscape view's scene and camera.
    pub(crate) scape: Lazy<super::scape::Scape>,
    /// The timeline view's lane and scale.
    pub(crate) timeline: Lazy<super::timeline::Timeline>,
    /// The metro map view's map and camera.
    pub(crate) metro: Lazy<super::metro::Metro>,
    /// The first-person view's room, player and overlays.
    pub(crate) fps: Lazy<super::fps::Fps>,
    /// The platformer view's level, character and overlays.
    pub(crate) plat: Lazy<super::plat::Plat>,
    /// The space views' size tree, focus and bars.
    pub(crate) space: Lazy<super::space::Space>,
    /// The calendar heatmap's table of files, selected days and day list.
    pub(crate) calendar: Lazy<super::calendar::Calendar>,
    /// The library's shelves, read lazily, and its layout.
    pub(crate) library: Lazy<super::library::Library>,
    /// The views left since the last paint, one bit each (kept by `view.rs`, where `ViewStates`' methods are, as they
    /// need the view kinds; only those methods touch it).
    pub(super) left: u16,
}

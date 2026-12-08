//! The parts the drawn views share, each generic over the view's own spot type: what lies under the pointer
//! ([`Hover`]), what the last frame drew ([`HitMap`]), the keyboard's place and the picking's anchor ([`Picks`]),
//! a drag's target with the pending press ([`DropState`], [`track`] for a view that marks it), what the background
//! scan works on ([`ScanSlot`]), a view drawn into the body as a whole ([`body_origin`], [`drop_into_shown`]), and the
//! game views' list panel ([`Finder`]).
//! A view holds them as fields and keeps only its own painter, input mapping and scene model beside them.

mod body;
mod drop_state;
mod finder;
mod hit_map;
mod hover;
mod picks;
mod scan_slot;

pub use body::{body_origin, drop_into_shown};
pub use drop_state::{DropState, DropView, into_itself, track};
pub use finder::{
    Finder, FinderHit, FinderInk, FinderKey, FinderRow, FinderStyle, FinderTexts, Found, Source, place_name,
};
pub use hit_map::HitMap;
pub use hover::Hover;
pub use picks::Picks;
pub use scan_slot::ScanSlot;

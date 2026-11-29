//! The parts the drawn views share, each generic over the view's own spot type: what lies under the pointer
//! ([`Hover`]), what the last frame drew ([`HitMap`]), the keyboard's place and the picking's anchor ([`Picks`]),
//! a drag's target with the pending press ([`DropState`]), and what the background scan works on ([`ScanSlot`]).
//! A view holds them as fields and keeps only its own painter, input mapping and scene model beside them.

mod drop_state;
mod hit_map;
mod hover;
mod picks;
mod scan_slot;

pub(in crate::list) use drop_state::DropState;
pub(in crate::list) use hit_map::HitMap;
pub(in crate::list) use hover::Hover;
pub(in crate::list) use picks::Picks;
pub(in crate::list) use scan_slot::ScanSlot;

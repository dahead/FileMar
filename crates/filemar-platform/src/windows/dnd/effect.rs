//! Drop effects between filemar's values and OLE's `DROPEFFECT` bits.

use crate::dnd::{DropEffect, DropEffects};
use windows::Win32::System::Ole::{DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, DROPEFFECT_NONE};

/// The effect a `DROPEFFECT` value stands for; with several bits set, move wins over copy over link.
pub(super) fn from_dropeffect(effect: DROPEFFECT) -> DropEffect {
    if effect.0 & DROPEFFECT_MOVE.0 != 0 {
        DropEffect::Move
    } else if effect.0 & DROPEFFECT_COPY.0 != 0 {
        DropEffect::Copy
    } else if effect.0 & DROPEFFECT_LINK.0 != 0 {
        DropEffect::Link
    } else {
        DropEffect::None
    }
}

pub(super) fn allowed_mask(allowed: DropEffects) -> DROPEFFECT {
    let mut mask = DROPEFFECT_NONE.0;
    for (on, bit) in
        [(allowed.copy, DROPEFFECT_COPY), (allowed.move_, DROPEFFECT_MOVE), (allowed.link, DROPEFFECT_LINK)]
    {
        if on {
            mask |= bit.0;
        }
    }
    DROPEFFECT(mask)
}

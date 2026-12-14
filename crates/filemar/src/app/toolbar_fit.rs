//! How the command bar fits the window's width ([`BarFit`]): when its groups and the open filter need more width
//! than there is, the groups collapse by themselves one after the other in `ToolbarGroup::GIVE_WAY` order, each into
//! one button with a menu of its buttons, and they expand again in the opposite order once there is room for them.
//! The widths come from the last frame ([`Measure`], measured while it is laid out), so the bar settles over a few
//! frames, one group per frame.

use filemar_core::toolbar::ToolbarGroup;
use gpui::{AnyElement, IntoElement as _, Styled as _, Window, canvas};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

/// A width the command bar measures while it is laid out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Measure {
    /// The filter's place: the width it has.
    Room,
    /// The groups before the filter: the width they have (less than they need while the window is too narrow).
    LeftShown,
    /// The groups before the filter: the width they need.
    LeftNeeded,
    /// The open filter's quick filter chips.
    Chips,
    /// The open filter's "Save search" or "Edit search".
    SearchAction,
    /// A shown group, in the form it has now.
    Group(ToolbarGroup),
}

/// A group collapsed because the bar's width was too small.
struct GivenWay {
    group: ToolbarGroup,
    /// Its width while it was expanded.
    expanded: f32,
}

/// What the bar measured and which groups gave way.
#[derive(Default)]
struct FitState {
    widths: RefCell<HashMap<Measure, f32>>,
    /// The width the filter's place needs now (its button, or the open filter without its summary).
    needed: Cell<f32>,
    /// The groups collapsed for the width, in the order they gave way.
    given: RefCell<Vec<GivenWay>>,
}

/// The command bar's fit to the window's width (shared with the measuring elements of the last frame).
#[derive(Clone, Default)]
pub(super) struct BarFit(Rc<FitState>);

/// A width change smaller than this is no change (rounding of the layout).
const SAME: f32 = 0.5;

impl BarFit {
    /// The width `what` had in the last frame; `None` before it was laid out once.
    pub(super) fn width(&self, what: Measure) -> Option<f32> {
        self.0.widths.borrow().get(&what).copied()
    }

    /// The filter's place needs `width` now.
    pub(super) fn set_needed(&self, width: f32) {
        self.0.needed.set(width);
    }

    /// The groups collapsed because the bar's width is too small.
    pub(super) fn collapsed(&self) -> Vec<ToolbarGroup> {
        self.0.given.borrow().iter().map(|g| g.group).collect()
    }

    /// An element of no size of its own that measures `what`: put it into the element to measure as an absolute
    /// child (the element `relative`). A changed width draws the bar once more, which then fits it again.
    pub(super) fn measure(&self, what: Measure) -> AnyElement {
        let fit = self.clone();
        canvas(
            move |bounds, window, _| {
                let width = f32::from(bounds.size.width);
                let old = fit.0.widths.borrow_mut().insert(what, width);
                if old.is_none_or(|old| (old - width).abs() > SAME) {
                    window.request_animation_frame();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
        .into_any_element()
    }

    /// Collapses or expands one group for the width the bar had in the last frame; `can_give_way` says which groups
    /// are shown, expanded by the user and have more than one button. A change draws the bar once more.
    pub(super) fn settle(&self, can_give_way: impl Fn(ToolbarGroup) -> bool, window: &Window) {
        let state = &self.0;
        let mut given = state.given.borrow_mut();
        given.retain(|g| can_give_way(g.group));
        let width = |what| state.widths.borrow().get(&what).copied();
        let squeezed = match (width(Measure::LeftNeeded), width(Measure::LeftShown)) {
            (Some(needed), Some(shown)) => (needed - shown).max(0.0),
            _ => 0.0,
        };
        let Some(room) = width(Measure::Room) else { return };
        let slack = room - state.needed.get() - squeezed;
        let changed = if slack < -SAME {
            let next = ToolbarGroup::GIVE_WAY.into_iter().find_map(|group| {
                let free = can_give_way(group) && !given.iter().any(|g| g.group == group);
                // A group not laid out yet waits for its width.
                free.then(|| width(Measure::Group(group))).flatten().map(|expanded| GivenWay { group, expanded })
            });
            next.map(|g| given.push(g)).is_some()
        } else {
            let back = given.last().is_some_and(|last| {
                let collapsed = width(Measure::Group(last.group)).unwrap_or(0.0);
                slack >= last.expanded - collapsed + SAME
            });
            back.then(|| given.pop()).is_some()
        };
        if changed {
            window.request_animation_frame();
        }
    }
}

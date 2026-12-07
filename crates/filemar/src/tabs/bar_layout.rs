//! The tab bar's geometry: the target position and width of every chip, split handle and tab, the units dragged
//! tabs drop between, scrolling of tabs that do not fit, and the dragged ghost. Computed once per frame into the
//! reusable buffers of [`BarFrame`]; `TabBar::layout` runs it and animates towards it.

use super::drag::Drag;
use super::geometry::{BarItemKey, Item, Kind, Strip, Unit, UnitKind};
use super::group::Group;
use super::motion::Motion;
use super::split::Half;
use super::split::SplitViews;
use super::strip::TabStrip;
use super::tab::TabId;
use filemar_core::session::GroupId;
use filemar_ui_base::theme::metrics as m;

/// One dragged item painted under the pointer.
#[derive(Clone, Copy, Debug)]
pub(crate) struct GhostItem {
    pub(crate) kind: Kind,
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) w: f32,
}

/// The bar as laid out for the last frame (the buffers are reused).
#[derive(Default)]
pub(crate) struct BarFrame {
    /// Chips, handles and tabs at their animated places.
    pub(crate) items: Vec<Item>,
    /// What dragged tabs drop before or after.
    pub(crate) units: Vec<Unit>,
    /// Each group's chip width (0 for a group without tabs).
    pub(crate) chip_widths: Vec<f32>,
    /// The dragged items under the pointer.
    pub(crate) ghost: Vec<GhostItem>,
    pub(crate) strip: Strip,
    pub(crate) tab_width: f32,
    /// The tab the dragged tabs hover over and would be dropped onto ([`super::drag::onto`]).
    pub(crate) onto: Option<TabId>,
}

/// Width of each half of a split view: the pair (handle and halves) is as wide as one tab, like Firefox.
pub(crate) fn half_width(tab_w: f32) -> f32 {
    ((tab_w - m::PAIR_HANDLE_WIDTH) / 2.0).max(m::TAB_PINNED_WIDTH)
}

/// The width tabs `ids` take in the bar side by side at tab width `tab_w` (a split view with both halves among them
/// as one tab).
pub(crate) fn tabs_width(strip: &TabStrip, pairs: &SplitViews, tab_w: f32, ids: &[TabId]) -> f32 {
    let mut w = 0.0;
    for &id in ids {
        let Some(i) = strip.position_of(id) else { continue };
        w += match pair_in(strip, pairs, i, ids) {
            Some(Half::Left) => m::PAIR_HANDLE_WIDTH + half_width(tab_w),
            Some(Half::Right) => half_width(tab_w),
            None if strip.tabs()[i].pinned() => m::TAB_PINNED_WIDTH,
            None => tab_w,
        };
    }
    w
}

/// Which half tab `i` is of a split view whose other half is among `ids` too.
fn pair_in(strip: &TabStrip, pairs: &SplitViews, i: usize, ids: &[TabId]) -> Option<Half> {
    let (l, r) = pairs.pair_of(strip.tabs(), i)?;
    let (half, other) = if l == i { (Half::Left, r) } else { (Half::Right, l) };
    ids.contains(&strip.tabs()[other].id()).then_some(half)
}

/// Computes the target position of every chip, handle and tab into `frame` (items, units, chip widths, tab width),
/// leaving out the dragged tabs. `chip_width` measures a group's chip (with its margins) for its member count;
/// `frozen` is the tab width kept after a close with the pointer.
pub(super) fn place(
    frame: &mut BarFrame,
    strip: &TabStrip,
    pairs: &SplitViews,
    frozen: Option<f32>,
    drag: Option<&Drag>,
    chip_width: &mut dyn FnMut(&Group, usize) -> f32,
) {
    let (items, units, chip_widths) = (&mut frame.items, &mut frame.units, &mut frame.chip_widths);
    items.clear();
    units.clear();
    chip_widths.clear();
    let tabs = strip.tabs();
    let groups = strip.groups().all();
    // A group without tabs has no chip in the bar, so it takes no room from the tabs.
    for group in groups {
        let count = strip.group_span(&group.id).len();
        chip_widths.push(if count == 0 { 0.0 } else { chip_width(group, count) });
    }
    let collapsed = |i: usize| strip.group_of(i).is_some_and(|g| g.collapsed);
    let pinned = strip.pinned_count();
    // A split view takes the room of one tab.
    let pairs_shown =
        (0..tabs.len()).filter(|&i| !collapsed(i) && pairs.pair_of(strip.tabs(), i).is_some_and(|(l, _)| l == i));
    let visible = (pinned..tabs.len()).filter(|&i| !collapsed(i)).count().saturating_sub(pairs_shown.count()).max(1);
    let chips: f32 = chip_widths.iter().sum::<f32>();
    let area = frame.strip;
    let avail = area.width() - chips - m::NEW_TAB_BUTTON - 8.0 - pinned as f32 * m::TAB_PINNED_WIDTH;
    let natural = (avail / visible as f32).clamp(m::TAB_MIN_WIDTH, m::TAB_MAX_WIDTH);
    let tab_w = frozen.filter(|f| f * visible as f32 <= avail).unwrap_or(natural);
    frame.tab_width = tab_w;

    let dragged = |id: TabId| drag.is_some_and(|d| d.ids().contains(&id));
    let group_drag = drag.is_some_and(|d| d.group().is_some());
    let mut x = area.left;
    let mut rest = 0usize;
    let mut prev_group: Option<&GroupId> = None;
    for (i, tab) in tabs.iter().enumerate() {
        if dragged(tab.id()) {
            continue;
        }
        let gi = tab.group().and_then(|g| strip.groups().index(g));
        let starts_group = tab.group().is_some() && tab.group() != prev_group;
        prev_group = tab.group();
        let is_collapsed = gi.is_some_and(|g| groups[g].collapsed);
        if let (true, Some(g)) = (starts_group, gi) {
            let w = chip_widths[g];
            units.push(Unit { first_tab: rest, kind: UnitKind::Chip(g), x0: x, x1: x + w });
            items.push(Item { kind: Kind::Chip(g), key: BarItemKey::Chip(groups[g].id), unit: units.len() - 1, x, w });
            x += w;
        }
        let joins_chip_unit = gi.is_some() && (is_collapsed || group_drag);
        // A split view: its handle stands before the left half; handle and halves are one unit (nothing lands
        // between the halves) as wide as one tab. A pair with a dragged half is two plain tabs.
        let pair = pairs.pair_of(strip.tabs(), i).filter(|&(l, r)| !dragged(tabs[l].id()) && !dragged(tabs[r].id()));
        let w = if is_collapsed {
            0.0
        } else if tab.pinned() {
            m::TAB_PINNED_WIDTH
        } else if pair.is_some() {
            half_width(tab_w)
        } else {
            tab_w
        };
        if let Some((left, _)) = pair.filter(|&(l, _)| l == i) {
            let hw = if is_collapsed { 0.0 } else { m::PAIR_HANDLE_WIDTH };
            match units.last_mut() {
                Some(u) if joins_chip_unit => u.x1 = x + hw,
                _ => {
                    let kind = gi.map_or(UnitKind::Fixed, UnitKind::Member);
                    units.push(Unit { first_tab: rest, kind, x0: x, x1: x + hw });
                }
            }
            let key = BarItemKey::Pair(tab.id());
            items.push(Item { kind: Kind::Pair(left), key, unit: units.len() - 1, x, w: hw });
            x += hw;
        }
        if joins_chip_unit || pair.is_some() {
            if let Some(u) = units.last_mut() {
                u.x1 = x + w;
            }
        } else {
            // Only a tab without a group takes dropped tabs (Firefox): over a member they move in between as usual.
            let kind = match gi {
                Some(g) => UnitKind::Member(g),
                None if tab.pinned() => UnitKind::Fixed,
                None => UnitKind::Tab(tab.id()),
            };
            units.push(Unit { first_tab: rest, kind, x0: x, x1: x + w });
        }
        items.push(Item { kind: Kind::Tab(i), key: BarItemKey::Tab(tab.id()), unit: units.len() - 1, x, w });
        x += w;
        rest += 1;
    }
}

/// Shifts the items from unit `k` on right by `width`: the gap dragged or incoming tabs would land in.
pub(super) fn open_gap(items: &mut [Item], k: usize, width: f32) {
    for item in items {
        if item.unit >= k {
            item.x += width;
        }
    }
}

/// Scrolls tabs that do not fit, so that a newly activated tab is visible; shifts items and units by the scroll.
pub(super) fn scroll_into_view(scroll: &mut f32, scrolled_to: &mut Option<TabId>, active: TabId, frame: &mut BarFrame) {
    let strip = frame.strip;
    let right = strip.right - m::NEW_TAB_BUTTON - 8.0;
    let end = frame.items.iter().map(|i| i.x + i.w).fold(strip.left, f32::max);
    let mut s = scroll.clamp(0.0, (end - right).max(0.0));
    if *scrolled_to != Some(active) {
        *scrolled_to = Some(active);
        if let Some(a) = frame.items.iter().find(|i| i.key == BarItemKey::Tab(active)) {
            if a.x - s < strip.left {
                s = a.x - strip.left;
            } else if a.x + a.w - s > right {
                s = (a.x + a.w - right).max(0.0);
            }
        }
    }
    *scroll = s;
    for item in &mut frame.items {
        item.x -= s;
    }
    for unit in &mut frame.units {
        unit.x0 -= s;
        unit.x1 -= s;
    }
}

/// The dragged tabs: in the bar at the pointer, or – detached – floating under the pointer. Their slots follow the
/// ghost, so on release they glide from where they were dropped into their place.
pub(super) fn ghost(frame: &mut BarFrame, motion: &mut Motion, strip: &TabStrip, pairs: &SplitViews, drag: &Drag) {
    let ghost = &mut frame.ghost;
    let area = frame.strip;
    let top = area.top + m::TAB_TOP_GAP;
    let (mut x, y) = if drag.detached() {
        (drag.pointer().x - drag.grab().x, drag.pointer().y - drag.grab().y)
    } else {
        (drag.ghost_x(area), top)
    };
    let tab_w = frame.tab_width;
    let mut tabs_follow = true;
    if let Some(gid) = drag.group()
        && let Some(g) = strip.groups().index(gid)
    {
        let w = frame.chip_widths.get(g).copied().unwrap_or(m::GROUP_CHIP_DOT);
        ghost.push(GhostItem { kind: Kind::Chip(g), x, y, w });
        motion.snap(BarItemKey::Chip(*gid), x, None);
        x += w;
        tabs_follow = !strip.groups().all()[g].collapsed;
    }
    if !tabs_follow {
        return;
    }
    for &id in drag.ids() {
        let Some(i) = strip.position_of(id) else { continue };
        // A split view dragged with both halves keeps its handle and half widths.
        let pair = pair_in(strip, pairs, i, drag.ids());
        if pair == Some(Half::Left) {
            let w = m::PAIR_HANDLE_WIDTH;
            ghost.push(GhostItem { kind: Kind::Pair(i), x, y, w });
            motion.snap(BarItemKey::Pair(id), x, None);
            x += w;
        }
        let w = match pair {
            Some(_) => half_width(tab_w),
            None if strip.tabs()[i].pinned() => m::TAB_PINNED_WIDTH,
            None => tab_w,
        };
        ghost.push(GhostItem { kind: Kind::Tab(i), x, y, w });
        motion.snap(BarItemKey::Tab(id), x, Some(w));
        x += w;
    }
}

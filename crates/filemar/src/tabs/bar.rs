//! Layout of the tab bar: target positions and widths of every chip and tab, animated towards them (keyed by tab
//! id, so tabs slide instead of jumping), the gap for dragged tabs, scrolling of tabs that do not fit, and the
//! dragged ghost. After closing a tab with the pointer, the tabs keep their width until the pointer leaves the bar,
//! so the next close button lands under the pointer (`filemar-ui` §3). The layout is computed once per frame into
//! reusable buffers; the elements are built from it in [`super::view`].

use super::Tabs;
use super::drag::{self, Drag, Pending, Unit};
use crate::anim::Anim;
use crate::theme::metrics as m;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

/// The tab strip in window points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Strip {
    pub(crate) left: f32,
    pub(crate) right: f32,
    pub(crate) top: f32,
    pub(crate) bottom: f32,
}

impl Strip {
    pub(crate) fn width(&self) -> f32 {
        self.right - self.left
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Kind {
    /// Group index.
    Chip(usize),
    /// Tab index.
    Tab(usize),
    /// The handle of a split view (index of its left half).
    Pair(usize),
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Item {
    pub(crate) kind: Kind,
    pub(crate) key: u64,
    pub(crate) unit: usize,
    pub(crate) x: f32,
    pub(crate) w: f32,
}

struct Slot {
    x: Anim,
    w: Anim,
    frame: u64,
}

/// One dragged item painted under the pointer.
#[derive(Clone, Copy, Debug)]
pub(crate) struct GhostItem {
    pub(crate) kind: Kind,
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) w: f32,
}

#[derive(Default)]
pub(crate) struct BarState {
    slots: HashMap<u64, Slot>,
    pub(crate) items: Vec<Item>,
    pub(crate) units: Vec<Unit>,
    pub(crate) chip_widths: Vec<f32>,
    /// Tab width kept after closing a tab with the pointer, until the pointer leaves the bar.
    pub(crate) frozen_width: Option<f32>,
    pub(crate) pending: Option<Pending>,
    pub(crate) drag: Option<Drag>,
    initialized: bool,
    frame: u64,
    pub(crate) tab_width: f32,
    /// Tabs that do not fit are scrolled by this much (points).
    pub(crate) scroll: f32,
    /// The tab the bar last scrolled into view (it follows the active tab only when that changes).
    scrolled_to: Option<u64>,
    /// Tabs from another window hovering at this x, and how many (a gap opens there).
    pub(crate) incoming: Option<(f32, usize)>,
    /// The tab strip of the last frame.
    pub(crate) strip: Strip,
    /// Some slot is still moving: the window asks for another frame.
    pub(crate) animating: bool,
    /// Ghost items of the drag (reused buffer).
    pub(crate) ghost: Vec<GhostItem>,
    /// The tab or chip under the pointer (its close button shows).
    pub(crate) hovered: Option<u64>,
    /// The pointer is over the tab strip (tabs keep their width after a close until it leaves).
    pub(crate) pointer_in: bool,
    /// The tab the dragged tabs hover over and would be dropped onto ([`drag::onto`]).
    pub(crate) onto: Option<u64>,
    /// A drag just ended on a chip: its click does not toggle the group.
    pub(crate) suppress_click: bool,
    /// The tab under a file drag and since when ([`crate::anim::now`]): it is shown after a moment.
    pub(crate) spring: Option<(u64, f64)>,
}

impl BarState {
    /// Index of the gap at window x `x` (dropping tabs from another window), in tab indices.
    pub(crate) fn tab_index_at(&self, tabs_len: usize, x: f32) -> usize {
        self.units.iter().find(|u| x < (u.x0 + u.x1) / 2.0).map_or(tabs_len, |u| u.first_tab)
    }

    /// Keeps the current tab width until the pointer leaves the bar (a tab was closed with the pointer).
    pub(crate) fn freeze_width(&mut self) {
        self.frozen_width = Some(self.tab_width);
    }
}

pub(crate) fn chip_key(group_id: &str) -> u64 {
    let mut h = DefaultHasher::new();
    group_id.hash(&mut h);
    h.finish() | 1 << 63
}

/// Key of a split view's handle (by its left half's id; tab ids never reach bit 62).
pub(crate) fn pair_key(left_id: u64) -> u64 {
    left_id | 1 << 62
}

/// Width of each half of a split view: the pair (handle and halves) is as wide as one tab, like Firefox.
pub(crate) fn half_width(tab_w: f32) -> f32 {
    ((tab_w - m::PAIR_HANDLE_WIDTH) / 2.0).max(m::TAB_PINNED_WIDTH)
}

/// The width tabs `ids` take in the bar side by side (a split view with both halves among them as one tab).
pub(crate) fn tabs_width(tabs: &Tabs, ids: &[u64]) -> f32 {
    let tab_w = tabs.bar.tab_width;
    let mut w = 0.0;
    for &id in ids {
        let Some(i) = tabs.position_of(id) else { continue };
        w += match pair_in(tabs, i, ids) {
            Some(true) => m::PAIR_HANDLE_WIDTH + half_width(tab_w),
            Some(false) => half_width(tab_w),
            None if tabs.tabs[i].pinned => m::TAB_PINNED_WIDTH,
            None => tab_w,
        };
    }
    w
}

/// Tab `i` is a half of a split view whose other half is among `ids` too: `Some(true)` for the left half.
fn pair_in(tabs: &Tabs, i: usize, ids: &[u64]) -> Option<bool> {
    let (l, r) = tabs.pair_of(i)?;
    let other = if l == i { r } else { l };
    ids.contains(&tabs.tabs[other].id).then_some(l == i)
}

/// Computes the target position of every chip and tab (with a gap where dragged tabs would land) and animates
/// towards it. `chip_width` measures a group's chip (with its margins) for its member count.
pub(crate) fn layout(
    tabs: &mut Tabs,
    strip: Strip,
    now: f64,
    dur: f32,
    chip_width: &mut dyn FnMut(&super::Group, usize) -> f32,
) {
    tabs.bar.strip = strip;
    let mut items = std::mem::take(&mut tabs.bar.items);
    let mut units = std::mem::take(&mut tabs.bar.units);
    let mut chip_widths = std::mem::take(&mut tabs.bar.chip_widths);
    items.clear();
    units.clear();
    chip_widths.clear();
    // A group without tabs has no chip in the bar, so it takes no room from the tabs.
    for group in &tabs.groups {
        let count = tabs.group_span(&group.id).len();
        chip_widths.push(if count == 0 { 0.0 } else { chip_width(group, count) });
    }
    let collapsed = |i: usize| tabs.group_of(i).is_some_and(|g| g.collapsed);
    let pinned = tabs.pinned_count();
    // A split view takes the room of one tab.
    let pairs = (0..tabs.tabs.len()).filter(|&i| !collapsed(i) && tabs.pair_of(i).is_some_and(|(l, _)| l == i));
    let visible = (pinned..tabs.tabs.len()).filter(|&i| !collapsed(i)).count().saturating_sub(pairs.count()).max(1);
    let chips: f32 = chip_widths.iter().sum::<f32>();
    let avail = strip.width() - chips - m::NEW_TAB_BUTTON - 8.0 - pinned as f32 * m::TAB_PINNED_WIDTH;
    let natural = (avail / visible as f32).clamp(m::TAB_MIN_WIDTH, m::TAB_MAX_WIDTH);
    let tab_w = tabs.bar.frozen_width.filter(|f| f * visible as f32 <= avail).unwrap_or(natural);
    tabs.bar.tab_width = tab_w;

    let drag = tabs.bar.drag.as_ref();
    let dragged = |id: u64| drag.is_some_and(|d| d.ids.contains(&id));
    let group_drag = drag.is_some_and(|d| d.group.is_some());
    let mut x = strip.left;
    let mut rest = 0usize;
    let mut prev_group: Option<&str> = None;
    for (i, tab) in tabs.tabs.iter().enumerate() {
        if dragged(tab.id) {
            continue;
        }
        let gi = tab.group.as_deref().and_then(|g| tabs.groups.iter().position(|x| x.id == g));
        let starts_group = tab.group.is_some() && tab.group.as_deref() != prev_group;
        prev_group = tab.group.as_deref();
        let is_collapsed = gi.is_some_and(|g| tabs.groups[g].collapsed);
        if let (true, Some(g)) = (starts_group, gi) {
            let w = chip_widths[g];
            units.push(Unit { first_tab: rest, group: Some(g), chip: true, tab: None, x0: x, x1: x + w });
            items.push(Item { kind: Kind::Chip(g), key: chip_key(&tabs.groups[g].id), unit: units.len() - 1, x, w });
            x += w;
        }
        let joins_chip_unit = gi.is_some() && (is_collapsed || group_drag);
        // A split view: its handle stands before the left half; handle and halves are one unit (nothing lands
        // between the halves) as wide as one tab. A pair with a dragged half is two plain tabs.
        let pair = tabs.pair_of(i).filter(|&(l, r)| !dragged(tabs.tabs[l].id) && !dragged(tabs.tabs[r].id));
        let w = if is_collapsed {
            0.0
        } else if tab.pinned {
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
                _ => units.push(Unit { first_tab: rest, group: gi, chip: false, tab: None, x0: x, x1: x + hw }),
            }
            let key = pair_key(tab.id);
            items.push(Item { kind: Kind::Pair(left), key, unit: units.len() - 1, x, w: hw });
            x += hw;
        }
        if joins_chip_unit || pair.is_some() {
            if let Some(u) = units.last_mut() {
                u.x1 = x + w;
            }
        } else {
            // Only a tab without a group takes dropped tabs (Firefox): over a member they move in between as usual.
            let plain = (!tab.pinned && gi.is_none()).then_some(tab.id);
            units.push(Unit { first_tab: rest, group: gi, chip: false, tab: plain, x0: x, x1: x + w });
        }
        items.push(Item { kind: Kind::Tab(i), key: tab.id, unit: units.len() - 1, x, w });
        x += w;
        rest += 1;
    }
    let active = tabs.tabs[tabs.active].id;
    scroll_into_view(&mut tabs.bar.scroll, &mut tabs.bar.scrolled_to, active, &mut items, &mut units, strip);
    // The gap for dragged tabs; none while they hover over a tab they would be dropped onto (it is highlighted).
    let mut onto = None;
    if let Some(d) = drag.filter(|d| !d.detached) {
        let probe = d.probe(strip);
        onto = d.group.is_none().then(|| drag::onto(&units, probe)).flatten();
        if onto.is_none() {
            open_gap(&mut items, drag::insertion(&units, probe), d.width);
        }
    }
    tabs.bar.onto = onto;
    // The gap for tabs from another window hovering here.
    if let Some((x, count)) = tabs.bar.incoming {
        let k = drag::insertion(&units, x);
        open_gap(&mut items, k, tab_w * count.clamp(1, 3) as f32);
    }
    tabs.bar.frame += 1;
    let frame = tabs.bar.frame;
    let first = !tabs.bar.initialized;
    tabs.bar.initialized = true;
    let mut moving = false;
    for item in &mut items {
        let slot = tabs.bar.slots.entry(item.key).or_insert_with(|| Slot {
            x: Anim::new(item.x),
            w: Anim::new(if first { item.w } else { 0.0 }),
            frame,
        });
        slot.frame = frame;
        slot.x.set(item.x, now, dur);
        slot.w.set(item.w, now, dur);
        item.x = slot.x.get(now, dur);
        item.w = slot.w.get(now, dur);
        moving |= slot.x.is_moving(now, dur) || slot.w.is_moving(now, dur);
    }
    let keep = |key: &u64| drag.is_some_and(|d| d.ids.iter().any(|&id| id == *key || pair_key(id) == *key));
    tabs.bar.slots.retain(|key, s| s.frame == frame || keep(key));
    tabs.bar.animating = moving;
    tabs.bar.items = items;
    tabs.bar.units = units;
    tabs.bar.chip_widths = chip_widths;
    ghost(tabs, strip);
}

fn open_gap(items: &mut [Item], k: usize, width: f32) {
    for item in items {
        if item.unit >= k {
            item.x += width;
        }
    }
}

/// Scrolls tabs that do not fit, so that a newly activated tab is visible; shifts items and units by the scroll.
fn scroll_into_view(
    scroll: &mut f32,
    scrolled_to: &mut Option<u64>,
    active: u64,
    items: &mut [Item],
    units: &mut [Unit],
    strip: Strip,
) {
    let right = strip.right - m::NEW_TAB_BUTTON - 8.0;
    let end = items.iter().map(|i| i.x + i.w).fold(strip.left, f32::max);
    let mut s = scroll.clamp(0.0, (end - right).max(0.0));
    if *scrolled_to != Some(active) {
        *scrolled_to = Some(active);
        if let Some(a) = items.iter().find(|i| i.key == active) {
            if a.x - s < strip.left {
                s = a.x - strip.left;
            } else if a.x + a.w - s > right {
                s = (a.x + a.w - right).max(0.0);
            }
        }
    }
    *scroll = s;
    for item in items {
        item.x -= s;
    }
    for unit in units {
        unit.x0 -= s;
        unit.x1 -= s;
    }
}

/// The dragged tabs: in the bar at the pointer, or – detached – floating under the pointer. Their slots follow the
/// ghost, so on release they glide from where they were dropped into their place.
fn ghost(tabs: &mut Tabs, strip: Strip) {
    let mut ghost = std::mem::take(&mut tabs.bar.ghost);
    ghost.clear();
    if let Some(drag) = tabs.bar.drag.as_ref() {
        let top = strip.top + m::TAB_TOP_GAP;
        let (mut x, y) = if drag.detached {
            (drag.pointer.x - drag.grab.x, drag.pointer.y - drag.grab.y)
        } else {
            (drag.ghost_x(strip), top)
        };
        let tab_w = tabs.bar.tab_width;
        let mut tabs_follow = true;
        if let Some(gid) = &drag.group
            && let Some(g) = tabs.groups.iter().position(|x| &x.id == gid)
        {
            let w = tabs.bar.chip_widths.get(g).copied().unwrap_or(m::GROUP_CHIP_DOT);
            ghost.push(GhostItem { kind: Kind::Chip(g), x, y, w });
            if let Some(slot) = tabs.bar.slots.get_mut(&chip_key(gid)) {
                slot.x.snap(x);
            }
            x += w;
            tabs_follow = !tabs.groups[g].collapsed;
        }
        if tabs_follow {
            for &id in &drag.ids {
                let Some(i) = tabs.position_of(id) else { continue };
                // A split view dragged with both halves keeps its handle and half widths.
                let pair = pair_in(tabs, i, &drag.ids);
                if pair == Some(true) {
                    let w = m::PAIR_HANDLE_WIDTH;
                    ghost.push(GhostItem { kind: Kind::Pair(i), x, y, w });
                    if let Some(slot) = tabs.bar.slots.get_mut(&pair_key(id)) {
                        slot.x.snap(x);
                    }
                    x += w;
                }
                let w = match pair {
                    Some(_) => half_width(tab_w),
                    None if tabs.tabs[i].pinned => m::TAB_PINNED_WIDTH,
                    None => tab_w,
                };
                ghost.push(GhostItem { kind: Kind::Tab(i), x, y, w });
                if let Some(slot) = tabs.bar.slots.get_mut(&id) {
                    slot.x.snap(x);
                    slot.w.snap(w);
                }
                x += w;
            }
        }
    }
    tabs.bar.ghost = ghost;
}

/// The group a single tab dragged in the bar would land in (its color is shown on the ghost before the drop).
pub(crate) fn ghost_target_group(tabs: &Tabs) -> Option<Option<&super::Group>> {
    let drag = tabs.bar.drag.as_ref().filter(|d| d.group.is_none() && !d.detached)?;
    // Onto a tab: a new group, which has no color yet.
    if tabs.bar.onto.is_some() {
        return Some(None);
    }
    let probe = drag.probe(tabs.bar.strip);
    let k = drag::insertion(&tabs.bar.units, probe);
    let group = drag::target_group(tabs, drag.ids[0], drag.ids.len(), &tabs.bar.units, k, probe);
    Some(group.and_then(|g| tabs.group(g)))
}

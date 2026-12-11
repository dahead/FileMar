//! Order and visibility of the navigation pane's sections. The user moves sections up and down (header context
//! menu, dragging the header) and hides the ones not wanted (setting, header context menu); sections missing from
//! a stored order (added in a later version) are appended in their default place, stored names this version does
//! not know are skipped.

use crate::step::Step;
use filemar_i18n::tr_mark;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SidebarSection {
    /// filemar's own favorite folders and files.
    Favorites,
    /// The system's user folders (Home, Desktop, Documents, Downloads …).
    QuickAccess,
    Cloud,
    Drives,
    Network,
    /// The tags (`crate::tags`): each one shows the items carrying it.
    Tags,
    /// The saved searches (`filemar_fs::search`): each one shows its results.
    SavedSearches,
}

impl SidebarSection {
    pub const ALL: [SidebarSection; 7] = [
        SidebarSection::Favorites,
        SidebarSection::QuickAccess,
        SidebarSection::Cloud,
        SidebarSection::Drives,
        SidebarSection::Network,
        SidebarSection::Tags,
        SidebarSection::SavedSearches,
    ];

    /// The header text (message id, translated with `t`).
    pub fn title(self) -> &'static str {
        match self {
            SidebarSection::Favorites => tr_mark!("common.favorites"),
            SidebarSection::QuickAccess => tr_mark!("sidebar.quick_access"),
            SidebarSection::Cloud => tr_mark!("sidebar.cloud"),
            SidebarSection::Drives => tr_mark!("sidebar.drives"),
            SidebarSection::Network => tr_mark!("sidebar.network"),
            SidebarSection::Tags => tr_mark!("common.tags"),
            SidebarSection::SavedSearches => tr_mark!("common.saved_searches"),
        }
    }
}

/// Whether something the user can hide is shown: a section of the navigation pane, a group of the command bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    Shown,
    Hidden,
}

impl Visibility {
    /// The other one.
    pub fn toggled(self) -> Visibility {
        match self {
            Visibility::Shown => Visibility::Hidden,
            Visibility::Hidden => Visibility::Shown,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SectionLayout {
    /// Display order (sections missing here follow in their default order).
    #[serde(deserialize_with = "known_sections")]
    pub order: Vec<SidebarSection>,
    #[serde(deserialize_with = "known_sections")]
    pub hidden: Vec<SidebarSection>,
}

/// The stored sections this version knows, read by their serde names (an older or newer version may have others).
fn known_sections<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<SidebarSection>, D::Error> {
    /// One stored entry: a section of this version, or anything else, skipped.
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Entry {
        Known(SidebarSection),
        Other(serde::de::IgnoredAny),
    }
    let entries = Vec::<Entry>::deserialize(d)?;
    Ok(entries
        .into_iter()
        .filter_map(|e| match e {
            Entry::Known(section) => Some(section),
            Entry::Other(_) => None,
        })
        .collect())
}

impl Default for SectionLayout {
    fn default() -> Self {
        Self { order: SidebarSection::ALL.to_vec(), hidden: Vec::new() }
    }
}

impl SectionLayout {
    /// Every section once, in display order (hidden ones included).
    pub fn ordered(&self) -> Vec<SidebarSection> {
        let mut out: Vec<SidebarSection> = Vec::with_capacity(SidebarSection::ALL.len());
        for &s in self.order.iter().chain(SidebarSection::ALL.iter()) {
            if !out.contains(&s) {
                out.push(s);
            }
        }
        out
    }

    pub fn is_hidden(&self, section: SidebarSection) -> bool {
        self.hidden.contains(&section)
    }

    pub fn visibility(&self, section: SidebarSection) -> Visibility {
        if self.is_hidden(section) { Visibility::Hidden } else { Visibility::Shown }
    }

    pub fn set_visibility(&mut self, section: SidebarSection, visibility: Visibility) {
        self.hidden.retain(|&s| s != section);
        if visibility == Visibility::Hidden {
            self.hidden.push(section);
        }
    }

    /// Moves `section` one place by `step` among the shown sections (hidden ones keep their place relative to
    /// them). Returns false when it is already at that end.
    pub fn move_section(&mut self, section: SidebarSection, step: Step) -> bool {
        let layout = self.clone();
        self.move_among(section, step, &|s| !layout.is_hidden(s))
    }

    /// Like [`Self::move_section`], counting only the sections for which `shown` is true (the pane leaves out
    /// empty sections, so swapping with one would change nothing visible).
    pub fn move_among(&mut self, section: SidebarSection, step: Step, shown: &dyn Fn(SidebarSection) -> bool) -> bool {
        let mut order = self.ordered();
        let Some(from) = order.iter().position(|&s| s == section) else { return false };
        // The next shown section in that direction is the one to swap with.
        let mut to = from;
        loop {
            let Some(next) = step.from(to, order.len()) else { return false };
            to = next;
            if shown(order[to]) {
                break;
            }
        }
        let item = order.remove(from);
        order.insert(to, item);
        self.order = order;
        true
    }

    /// Puts `section` where `target` stands (dragged onto its header): the sections between shift by one. Returns
    /// false when both are the same.
    pub fn move_to(&mut self, section: SidebarSection, target: SidebarSection) -> bool {
        let mut order = self.ordered();
        let (Some(from), Some(to)) =
            (order.iter().position(|&s| s == section), order.iter().position(|&s| s == target))
        else {
            return false;
        };
        if !move_entry(&mut order, from, to) {
            return false;
        }
        self.order = order;
        true
    }

    /// Where `section` stands in the display order (which holds every section).
    pub fn position(&self, section: SidebarSection) -> usize {
        self.ordered().into_iter().take_while(|&s| s != section).count()
    }

    /// Whether `section` can move by `step` (a shown section lies in that direction).
    pub fn can_move(&self, section: SidebarSection, step: Step) -> bool {
        self.clone().move_section(section, step)
    }

    /// Whether `section` can move by `step` among the sections for which `shown` is true.
    pub fn can_move_among(&self, section: SidebarSection, step: Step, shown: &dyn Fn(SidebarSection) -> bool) -> bool {
        self.clone().move_among(section, step, shown)
    }
}

/// Moves the entry at `from` to position `to` in one of the user's lists the pane shows (favorites, tags, saved
/// searches, sections), the entries between shifting by one; false when either is out of range or both are equal.
pub fn move_entry<T>(list: &mut Vec<T>, from: usize, to: usize) -> bool {
    if from >= list.len() || to >= list.len() || from == to {
        return false;
    }
    let item = list.remove(from);
    list.insert(to, item);
    true
}

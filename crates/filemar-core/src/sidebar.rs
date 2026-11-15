//! Order and visibility of the navigation pane's sections. The user moves sections up and down and hides the ones
//! not wanted (setting, header context menu); sections missing from a stored order (added in a later version) are
//! appended in their default place, stored names this version does not know are skipped.

use crate::tr_mark;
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
}

impl SidebarSection {
    pub const ALL: [SidebarSection; 6] = [
        SidebarSection::Favorites,
        SidebarSection::QuickAccess,
        SidebarSection::Cloud,
        SidebarSection::Drives,
        SidebarSection::Network,
        SidebarSection::Tags,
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

/// The stored section names this version knows (an older or newer version may have others).
fn known_sections<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<SidebarSection>, D::Error> {
    let names = Vec::<String>::deserialize(d)?;
    Ok(names.iter().filter_map(|n| SidebarSection::ALL.into_iter().find(|s| format!("{s:?}") == *n)).collect())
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

    pub fn set_hidden(&mut self, section: SidebarSection, hidden: bool) {
        self.hidden.retain(|&s| s != section);
        if hidden {
            self.hidden.push(section);
        }
    }

    /// Moves `section` by `delta` places among the shown sections (hidden ones keep their place relative to
    /// them). Returns false when it is already at that end.
    pub fn move_section(&mut self, section: SidebarSection, delta: isize) -> bool {
        let layout = self.clone();
        self.move_among(section, delta, &|s| !layout.is_hidden(s))
    }

    /// Like [`Self::move_section`], counting only the sections for which `shown` is true (the pane leaves out
    /// empty sections, so swapping with one would change nothing visible).
    pub fn move_among(
        &mut self,
        section: SidebarSection,
        delta: isize,
        shown: &dyn Fn(SidebarSection) -> bool,
    ) -> bool {
        let mut order = self.ordered();
        let Some(from) = order.iter().position(|&s| s == section) else { return false };
        // The next shown section in that direction is the one to swap with.
        let mut to = from as isize;
        loop {
            to += delta.signum();
            if to < 0 || to >= order.len() as isize {
                return false;
            }
            if shown(order[to as usize]) {
                break;
            }
        }
        let item = order.remove(from);
        order.insert(to as usize, item);
        self.order = order;
        true
    }

    /// Whether `section` can move by `delta` (a shown section lies in that direction).
    pub fn can_move(&self, section: SidebarSection, delta: isize) -> bool {
        self.clone().move_section(section, delta)
    }

    /// Whether `section` can move by `delta` among the sections for which `shown` is true.
    pub fn can_move_among(
        &self,
        section: SidebarSection,
        delta: isize,
        shown: &dyn Fn(SidebarSection) -> bool,
    ) -> bool {
        self.clone().move_among(section, delta, shown)
    }
}

#[cfg(test)]
mod tests {
    use super::SidebarSection::*;
    use super::*;

    #[test]
    fn missing_sections_are_appended() {
        let layout = SectionLayout { order: vec![Drives, Cloud], hidden: Vec::new() };
        assert_eq!(layout.ordered(), vec![Drives, Cloud, Favorites, QuickAccess, Network, Tags]);
    }

    #[test]
    fn unknown_stored_sections_are_skipped() {
        let layout: SectionLayout =
            toml::from_str("order = [\"Pinned\", \"Drives\"]\nhidden = [\"Bookmarks\"]").unwrap();
        assert_eq!((layout.order, layout.hidden), (vec![Drives], Vec::new()));
    }

    #[test]
    fn move_skips_hidden_sections() {
        let mut layout = SectionLayout::default();
        layout.set_hidden(Favorites, true);
        assert!(layout.move_section(Cloud, -1));
        assert_eq!(&layout.ordered()[..3], &[Favorites, Cloud, QuickAccess]);
    }

    #[test]
    fn first_section_cannot_move_up() {
        let layout = SectionLayout::default();
        assert!(!layout.can_move(Favorites, -1));
    }
}

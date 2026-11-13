//! Order and visibility of the navigation pane's sections. The user moves sections up and down and hides the ones
//! not wanted (setting, header context menu); sections missing from a stored order (added in a later version) are
//! appended in their default place.

use crate::tr_mark;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SidebarSection {
    /// Windows: the folders pinned in Explorer's Quick access; Linux: filemar's own pinned folders.
    Pinned,
    /// filemar's own favorite folders and files.
    Favorites,
    /// The system's user folders (Home, Desktop, Documents, Downloads …).
    QuickAccess,
    Cloud,
    /// Linux: the GTK bookmarks (Nautilus, the GTK file dialog).
    Bookmarks,
    Drives,
    Network,
    /// The sections of plugins (each with its own header; moved as one block).
    Plugins,
}

impl SidebarSection {
    pub const ALL: [SidebarSection; 8] = [
        SidebarSection::Pinned,
        SidebarSection::Favorites,
        SidebarSection::QuickAccess,
        SidebarSection::Cloud,
        SidebarSection::Bookmarks,
        SidebarSection::Drives,
        SidebarSection::Network,
        SidebarSection::Plugins,
    ];

    /// The header text (US English key).
    pub fn title(self) -> &'static str {
        match self {
            SidebarSection::Pinned => tr_mark!("Pinned"),
            SidebarSection::Favorites => tr_mark!("Favorites"),
            SidebarSection::QuickAccess => tr_mark!("Quick access"),
            SidebarSection::Cloud => tr_mark!("Cloud"),
            SidebarSection::Bookmarks => tr_mark!("Bookmarks"),
            SidebarSection::Drives => tr_mark!("Drives"),
            SidebarSection::Network => tr_mark!("Network"),
            SidebarSection::Plugins => tr_mark!("Plugins"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SectionLayout {
    /// Display order (sections missing here follow in their default order).
    pub order: Vec<SidebarSection>,
    pub hidden: Vec<SidebarSection>,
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
        let layout = SectionLayout { order: vec![Drives, Pinned], hidden: Vec::new() };
        assert_eq!(layout.ordered(), vec![Drives, Pinned, Favorites, QuickAccess, Cloud, Bookmarks, Network, Plugins]);
    }

    #[test]
    fn move_skips_hidden_sections() {
        let mut layout = SectionLayout::default();
        layout.set_hidden(Favorites, true);
        assert!(layout.move_section(QuickAccess, -1));
        assert_eq!(&layout.ordered()[..3], &[QuickAccess, Pinned, Favorites]);
    }

    #[test]
    fn first_section_cannot_move_up() {
        let layout = SectionLayout::default();
        assert!(!layout.can_move(Pinned, -1));
    }
}

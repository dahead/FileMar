//! The places the number keys reach: a tag of the user's tag list ([`TagSlot`], Ctrl+Alt+1 … 9) and a tab
//! ([`TabSlot`], Ctrl+1 … 9). The command table has one entry per place.

use filemar_core::keys::Key;
use filemar_i18n::tr_mark;

/// The number keys 1 … 9, in order.
const NUMBER_KEYS: [Key; 9] =
    [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9];

/// One of the first nine places of the tag list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct TagSlot(u8);

impl TagSlot {
    pub(crate) const ALL: [TagSlot; 9] =
        [TagSlot(0), TagSlot(1), TagSlot(2), TagSlot(3), TagSlot(4), TagSlot(5), TagSlot(6), TagSlot(7), TagSlot(8)];

    /// The place in the tag list, counted from 0.
    pub(crate) fn index(self) -> usize {
        usize::from(self.0)
    }

    /// The place as the user counts it, 1 … 9.
    pub(crate) fn number(self) -> u8 {
        self.0 + 1
    }

    /// The number key that reaches it.
    pub(crate) fn key(self) -> Key {
        NUMBER_KEYS[self.index()]
    }

    /// The command's name, a message id.
    pub(crate) fn label(self) -> &'static str {
        match self.0 {
            0 => tr_mark!("cmd.tag_1"),
            1 => tr_mark!("cmd.tag_2"),
            2 => tr_mark!("cmd.tag_3"),
            3 => tr_mark!("cmd.tag_4"),
            4 => tr_mark!("cmd.tag_5"),
            5 => tr_mark!("cmd.tag_6"),
            6 => tr_mark!("cmd.tag_7"),
            7 => tr_mark!("cmd.tag_8"),
            _ => tr_mark!("cmd.tag_9"),
        }
    }
}

/// A tab the number keys show: one of the first eight, or the last one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum TabSlot {
    /// The tab at this place, counted from 0 (below 8; only [`TabSlot::ALL`] makes them).
    Nth(u8),
    Last,
}

impl TabSlot {
    pub(crate) const ALL: [TabSlot; 9] = [
        TabSlot::Nth(0),
        TabSlot::Nth(1),
        TabSlot::Nth(2),
        TabSlot::Nth(3),
        TabSlot::Nth(4),
        TabSlot::Nth(5),
        TabSlot::Nth(6),
        TabSlot::Nth(7),
        TabSlot::Last,
    ];

    /// The position of the tab it shows among `count` tabs; `None` when there is no such tab.
    pub(crate) fn tab(self, count: usize) -> Option<usize> {
        match self {
            TabSlot::Nth(n) => Some(usize::from(n)).filter(|&i| i < count),
            TabSlot::Last => count.checked_sub(1),
        }
    }

    /// Whether the slot's entry carries the check mark while tab `active` of `count` is shown: the slot that shows
    /// it, the last tab's only while no numbered slot reaches that tab (one mark, not two).
    pub(crate) fn marks(self, active: usize, count: usize) -> bool {
        let numbered = |s: &TabSlot| matches!(s, TabSlot::Nth(_)) && s.tab(count) == Some(active);
        self.tab(count) == Some(active)
            && match self {
                TabSlot::Nth(_) => true,
                TabSlot::Last => !Self::ALL.iter().any(numbered),
            }
    }

    /// The place as the user counts it: 1 … 8, and 9 for the last tab.
    pub(crate) fn number(self) -> u8 {
        match self {
            TabSlot::Nth(n) => n + 1,
            TabSlot::Last => 9,
        }
    }

    /// The number key that reaches it.
    pub(crate) fn key(self) -> Key {
        NUMBER_KEYS[usize::from(self.number() - 1)]
    }

    /// The command's name, a message id.
    pub(crate) fn label(self) -> &'static str {
        match self {
            TabSlot::Nth(0) => tr_mark!("cmd.tab_1"),
            TabSlot::Nth(1) => tr_mark!("cmd.tab_2"),
            TabSlot::Nth(2) => tr_mark!("cmd.tab_3"),
            TabSlot::Nth(3) => tr_mark!("cmd.tab_4"),
            TabSlot::Nth(4) => tr_mark!("cmd.tab_5"),
            TabSlot::Nth(5) => tr_mark!("cmd.tab_6"),
            TabSlot::Nth(6) => tr_mark!("cmd.tab_7"),
            TabSlot::Nth(_) => tr_mark!("cmd.tab_8"),
            TabSlot::Last => tr_mark!("cmd.last_tab"),
        }
    }
}

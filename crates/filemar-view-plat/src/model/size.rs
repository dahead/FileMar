//! A file's size class: the five steps of size the level tells apart, with the same fixed bounds in every folder, so
//! two files of one class always look alike. A file shows its class as a small meter of rising bars at its foot, as
//! many of them lit as the class's place in the order.

/// A file's size class, smallest first; the bounds are in the units the app shows sizes in (1 KB = 1024 bytes).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum SizeClass {
    /// Below 100 KB.
    Tiny,
    /// Below 1 MB.
    Small,
    /// Below 10 MB.
    Medium,
    /// Below 1 GB.
    Large,
    /// 1 GB or more.
    Huge,
}

impl SizeClass {
    pub(crate) const ALL: [SizeClass; 5] =
        [SizeClass::Tiny, SizeClass::Small, SizeClass::Medium, SizeClass::Large, SizeClass::Huge];
    /// The bars of the size meter, one per class.
    pub(crate) const BARS: usize = Self::ALL.len();

    /// The class of a file of `bytes` bytes.
    pub(crate) fn of(bytes: u64) -> SizeClass {
        Self::ALL.into_iter().find(|c| c.upper_bound().is_none_or(|end| bytes < end)).unwrap_or(SizeClass::Huge)
    }

    /// Where the class ends (`None`: the top class has no end).
    pub(crate) fn upper_bound(self) -> Option<u64> {
        match self {
            SizeClass::Tiny => Some(100 << 10),
            SizeClass::Small => Some(1 << 20),
            SizeClass::Medium => Some(10 << 20),
            SizeClass::Large => Some(1 << 30),
            SizeClass::Huge => None,
        }
    }

    /// Where the class starts.
    pub(crate) fn lower_bound(self) -> u64 {
        let below = Self::ALL.into_iter().take_while(|&c| c != self).last();
        below.and_then(SizeClass::upper_bound).unwrap_or(0)
    }

    /// How many bars of the size meter a file of this class lights: 1 for the smallest class, [`Self::BARS`] for
    /// the largest.
    pub(crate) fn lit_bars(self) -> usize {
        self as usize + 1
    }
}

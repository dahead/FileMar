//! The choices and texts of the quick filter chips: kind, size, date modified and file type. An inactive chip shows
//! its name and opens its choices; an active one shows the choice and has its own remove button.

use filemar_core::i18n::t;
use filemar_core::listing::filter::{Age, Kind, MinSize, QuickFilter};
use filemar_core::tr_mark;

pub const KINDS: [(Kind, &str); 3] =
    [(Kind::Any, tr_mark!("Any")), (Kind::Files, tr_mark!("Files only")), (Kind::Folders, tr_mark!("Folders only"))];
pub const SIZES: [(MinSize, &str); 4] = [
    (MinSize::Any, tr_mark!("Any size")),
    (MinSize::OneMb, tr_mark!("At least 1 MB")),
    (MinSize::HundredMb, tr_mark!("At least 100 MB")),
    (MinSize::OneGb, tr_mark!("At least 1 GB")),
];
pub const AGES: [(Age, &str); 5] = [
    (Age::Any, tr_mark!("Any time")),
    (Age::Today, tr_mark!("Today")),
    (Age::ThisWeek, tr_mark!("This week")),
    (Age::ThisMonth, tr_mark!("This month")),
    (Age::ThisYear, tr_mark!("This year")),
];

/// The four chips, left to right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chip {
    Kind,
    Size,
    Age,
    Type,
}

pub const CHIPS: [Chip; 4] = [Chip::Kind, Chip::Size, Chip::Age, Chip::Type];

impl Chip {
    /// Name of the inactive chip.
    pub fn name(self) -> &'static str {
        t(match self {
            Chip::Kind => tr_mark!("Kind"),
            Chip::Size => tr_mark!("Size"),
            Chip::Age => tr_mark!("Date modified"),
            Chip::Type => tr_mark!("Type"),
        })
    }

    pub fn is_active(self, q: &QuickFilter) -> bool {
        match self {
            Chip::Kind => q.kind != Kind::Any,
            Chip::Size => q.min_size != MinSize::Any,
            Chip::Age => q.age != Age::Any,
            Chip::Type => q.extension.is_some(),
        }
    }

    /// Text of the active chip.
    pub fn value(self, q: &QuickFilter) -> String {
        match self {
            Chip::Kind => filemar_core::tf!("Kind: {}", label_of(&KINDS, q.kind)),
            Chip::Size => label_of(&SIZES, q.min_size).replace(t("At least"), "≥"),
            Chip::Age => age_chip(q.age).to_owned(),
            Chip::Type => q.extension.as_ref().map(|e| filemar_core::tf!("Type: .{}", e)).unwrap_or_default(),
        }
    }

    /// The filter without this chip's choice.
    pub fn remove(self, q: &mut QuickFilter) {
        match self {
            Chip::Kind => q.kind = Kind::Any,
            Chip::Size => q.min_size = MinSize::Any,
            Chip::Age => q.age = Age::Any,
            Chip::Type => q.extension = None,
        }
    }

    /// Tooltip of the remove button.
    pub fn remove_tip(self) -> &'static str {
        t(match self {
            Chip::Kind => tr_mark!("Remove the kind filter"),
            Chip::Size => tr_mark!("Remove the size filter"),
            Chip::Age => tr_mark!("Remove the date modified filter"),
            Chip::Type => tr_mark!("Remove the type filter"),
        })
    }
}

pub fn label_of<T: PartialEq + Copy>(table: &[(T, &'static str)], value: T) -> &'static str {
    table.iter().find(|(v, _)| *v == value).map_or("", |&(_, l)| t(l))
}

/// Text of the active date chip.
fn age_chip(age: Age) -> &'static str {
    match age {
        Age::Any => "",
        Age::Today => t("Modified: today"),
        Age::ThisWeek => t("Modified: this week"),
        Age::ThisMonth => t("Modified: this month"),
        Age::ThisYear => t("Modified: this year"),
    }
}

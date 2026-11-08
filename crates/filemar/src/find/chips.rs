//! The choices and texts of the quick filter chips: kind, size, date modified and file type. An inactive chip shows
//! its name and opens its choices; an active one shows the choice and has its own remove button.

use filemar_core::i18n::t;
use filemar_core::listing::filter::{Age, Kind, MinSize, QuickFilter};

pub const KINDS: [(Kind, &str); 3] = [(Kind::Any, "Any"), (Kind::Files, "Files only"), (Kind::Folders, "Folders only")];
pub const SIZES: [(MinSize, &str); 4] = [
    (MinSize::Any, "Any size"),
    (MinSize::OneMb, "At least 1 MB"),
    (MinSize::HundredMb, "At least 100 MB"),
    (MinSize::OneGb, "At least 1 GB"),
];
pub const AGES: [(Age, &str); 5] = [
    (Age::Any, "Any time"),
    (Age::Today, "Today"),
    (Age::ThisWeek, "This week"),
    (Age::ThisMonth, "This month"),
    (Age::ThisYear, "This year"),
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
            Chip::Kind => "Kind",
            Chip::Size => "Size",
            Chip::Age => "Date modified",
            Chip::Type => "Type",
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
            Chip::Kind => "Remove the kind filter",
            Chip::Size => "Remove the size filter",
            Chip::Age => "Remove the date modified filter",
            Chip::Type => "Remove the type filter",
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

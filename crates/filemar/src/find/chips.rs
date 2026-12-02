//! The choices and texts of the quick filter chips: kind, size, date modified and file type. An inactive chip shows
//! its name and opens its choices; an active one shows the choice and has its own remove button.

use filemar_fs::listing::{Age, Kind, MinSize, QuickFilter};
use filemar_i18n::t;
use filemar_i18n::tr_mark;

pub(crate) const KINDS: [(Kind, &str); 3] = [
    (Kind::Any, tr_mark!("find.any")),
    (Kind::Files, tr_mark!("find.files_only")),
    (Kind::Folders, tr_mark!("find.folders_only")),
];
pub(crate) const SIZES: [(MinSize, &str); 4] = [
    (MinSize::Any, tr_mark!("find.any_size")),
    (MinSize::OneMb, tr_mark!("find.at_least_1_mb")),
    (MinSize::HundredMb, tr_mark!("find.at_least_100_mb")),
    (MinSize::OneGb, tr_mark!("find.at_least_1_gb")),
];
pub(crate) const AGES: [(Age, &str); 5] = [
    (Age::Any, tr_mark!("find.any_time")),
    (Age::Today, tr_mark!("common.today")),
    (Age::ThisWeek, tr_mark!("find.this_week")),
    (Age::ThisMonth, tr_mark!("find.this_month")),
    (Age::ThisYear, tr_mark!("find.this_year")),
];

/// The five chips, left to right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Chip {
    Kind,
    Size,
    Age,
    Type,
    Tag,
}

pub(crate) const CHIPS: [Chip; 5] = [Chip::Kind, Chip::Size, Chip::Age, Chip::Type, Chip::Tag];

impl Chip {
    /// Name of the inactive chip.
    pub(crate) fn name(self) -> &'static str {
        t(match self {
            Chip::Kind => tr_mark!("find.kind"),
            Chip::Size => tr_mark!("common.size"),
            Chip::Age => tr_mark!("common.date_modified"),
            Chip::Type => tr_mark!("common.type"),
            Chip::Tag => tr_mark!("find.tag"),
        })
    }

    pub(crate) fn is_active(self, q: &QuickFilter) -> bool {
        match self {
            Chip::Kind => q.kind != Kind::Any,
            Chip::Size => q.min_size != MinSize::Any,
            Chip::Age => q.age != Age::Any,
            Chip::Type => q.extension.is_some(),
            Chip::Tag => q.tag.is_some(),
        }
    }

    /// Text of the active chip.
    pub(crate) fn value(self, q: &QuickFilter) -> String {
        match self {
            Chip::Kind => filemar_i18n::tf!("find.kind_value", label_of(&KINDS, q.kind)),
            Chip::Size => label_of(&SIZES, q.min_size).replace(t("find.at_least"), "≥"),
            Chip::Age => age_chip(q.age).to_owned(),
            Chip::Type => q.extension.as_ref().map(|e| filemar_i18n::tf!("find.type_value", e)).unwrap_or_default(),
            Chip::Tag => q.tag.as_ref().map(|n| filemar_i18n::tf!("find.tag_value", n)).unwrap_or_default(),
        }
    }

    /// The filter without this chip's choice.
    pub(crate) fn remove(self, q: &mut QuickFilter) {
        match self {
            Chip::Kind => q.kind = Kind::Any,
            Chip::Size => q.min_size = MinSize::Any,
            Chip::Age => q.age = Age::Any,
            Chip::Type => q.extension = None,
            Chip::Tag => q.tag = None,
        }
    }

    /// Tooltip of the remove button.
    pub(crate) fn remove_tip(self) -> &'static str {
        t(match self {
            Chip::Kind => tr_mark!("find.remove_kind_filter"),
            Chip::Size => tr_mark!("find.remove_size_filter"),
            Chip::Age => tr_mark!("find.remove_date_modified_filter"),
            Chip::Type => tr_mark!("find.remove_type_filter"),
            Chip::Tag => tr_mark!("find.remove_tag_filter"),
        })
    }
}

pub(crate) fn label_of<T: PartialEq + Copy>(table: &[(T, &'static str)], value: T) -> &'static str {
    table.iter().find(|(v, _)| *v == value).map_or("", |&(_, l)| t(l))
}

/// Text of the active date chip.
fn age_chip(age: Age) -> &'static str {
    match age {
        Age::Any => "",
        Age::Today => t("find.modified_today"),
        Age::ThisWeek => t("find.modified_week"),
        Age::ThisMonth => t("find.modified_month"),
        Age::ThisYear => t("find.modified_year"),
    }
}

//! The choices and texts of the quick filter chips: kind, size, date modified and file type. An inactive chip shows
//! its name and opens its choices; an active one shows the choice and has its own remove button.

use filemar_fs::listing::{Age, Kind, MinSize, QuickFilter};
use filemar_fs::search::SizeLimit;
use filemar_i18n::{t, tf, tr_mark};

/// A value of a chip with a fixed set of choices: the choices in menu order, each worded for the menu and for the
/// active chip.
pub(crate) trait ChipChoice: Copy + PartialEq + 'static {
    const ALL: &'static [Self];

    /// The choice in the chip's menu.
    fn label(self) -> &'static str;

    /// The text of the active chip; nothing for the choice that leaves the chip inactive.
    fn chip_label(self) -> String;
}

impl ChipChoice for Kind {
    const ALL: &'static [Self] = &[Kind::Any, Kind::Files, Kind::Folders];

    fn label(self) -> &'static str {
        t(match self {
            Kind::Any => tr_mark!("find.any"),
            Kind::Files => tr_mark!("find.files_only"),
            Kind::Folders => tr_mark!("find.folders_only"),
        })
    }

    fn chip_label(self) -> String {
        match self {
            Kind::Any => String::new(),
            Kind::Files | Kind::Folders => tf!("find.kind_value", self.label()),
        }
    }
}

impl ChipChoice for MinSize {
    const ALL: &'static [Self] = &[MinSize::Any, MinSize::OneMb, MinSize::HundredMb, MinSize::OneGb];

    fn label(self) -> &'static str {
        t(match self {
            MinSize::Any => tr_mark!("find.any_size"),
            MinSize::OneMb => tr_mark!("find.at_least_1_mb"),
            MinSize::HundredMb => tr_mark!("find.at_least_100_mb"),
            MinSize::OneGb => tr_mark!("find.at_least_1_gb"),
        })
    }

    fn chip_label(self) -> String {
        Option::<SizeLimit>::from(self).map(|size| tf!("find.size_value", size)).unwrap_or_default()
    }
}

impl ChipChoice for Age {
    const ALL: &'static [Self] = &[Age::Any, Age::Today, Age::ThisWeek, Age::ThisMonth, Age::ThisYear];

    fn label(self) -> &'static str {
        t(match self {
            Age::Any => tr_mark!("find.any_time"),
            Age::Today => tr_mark!("common.today"),
            Age::ThisWeek => tr_mark!("find.this_week"),
            Age::ThisMonth => tr_mark!("find.this_month"),
            Age::ThisYear => tr_mark!("find.this_year"),
        })
    }

    fn chip_label(self) -> String {
        match self {
            Age::Any => String::new(),
            Age::Today => t("find.modified_today").to_owned(),
            Age::ThisWeek => t("find.modified_week").to_owned(),
            Age::ThisMonth => t("find.modified_month").to_owned(),
            Age::ThisYear => t("find.modified_year").to_owned(),
        }
    }
}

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
            Chip::Kind => q.kind.chip_label(),
            Chip::Size => q.min_size.chip_label(),
            Chip::Age => q.age.chip_label(),
            Chip::Type => q.extension.as_ref().map(|e| tf!("find.type_value", e)).unwrap_or_default(),
            Chip::Tag => q.tag.as_ref().map(|n| tf!("find.tag_value", n)).unwrap_or_default(),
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

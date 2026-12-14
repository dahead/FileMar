//! The list's facts for the rows' cells ([`RowFacts`]): read from the parts [`ListInfo`] borrows, which the app's
//! columns get back by type ([`ListInfo::of_facts`]).

use super::super::annotations::{Annotations, SourceItem};
use super::super::browsing::Browsing;
use super::super::finding::Finding;
use super::super::grouping::Grouping;
use super::super::interaction::TypeAhead;
use super::ListInfo;
use crate::compared::Checksum;
use filemar_core::view_sections::ViewSections;
use filemar_fs::listing::{FileType, GroupLabel, ItemIx};
use filemar_fs::search::LineMatch;
use filemar_fs::tags::TagSet;
use filemar_fs::usage::MediaInfo;
use filemar_platform::TrashEntry;
use filemar_view::core::{IndexStamp, ListCore};
use filemar_view::rows::{RowFacts, ShownGroups, part_of, type_fallback};
use filemar_view::view_host::ItemIcons;
use std::any::{Any, TypeId};

impl<'a> ListInfo<'a> {
    /// The list's parts behind `facts`, as the list handed them to the rows (`None`: facts of another kind).
    pub(in crate::list) fn of_facts(facts: &'a dyn RowFacts) -> Option<ListInfo<'a>> {
        Some(ListInfo::new(
            part_of::<Finding>(facts)?,
            part_of::<Annotations>(facts)?,
            part_of::<Browsing>(facts)?,
            part_of::<TypeAhead>(facts)?,
            part_of::<ViewSections>(facts)?,
            part_of::<Grouping>(facts)?,
            *part_of::<IndexStamp>(facts)?,
        ))
    }

    /// The first matching line of search hit `i` (a search by contents).
    pub(in crate::list) fn search_match(&self, i: ItemIx) -> Option<&'a LineMatch> {
        self.finding.results()?.match_of(i)
    }

    /// What the header of item `i` said, once it is read (dimensions, duration).
    pub(in crate::list) fn media(&self, i: ItemIx) -> Option<&'a MediaInfo> {
        self.annotations.facts().media(self.index, i)
    }

    /// The trash's entry of item `i` (where and when it was deleted), in the trash.
    pub(in crate::list) fn trash_entry(&self, i: ItemIx) -> Option<&'a TrashEntry> {
        match self.annotations.source().item(i) {
            SourceItem::Trash(entry) => Some(entry),
            SourceItem::Drive(_) | SourceItem::Real(_) | SourceItem::InPlace => None,
        }
    }

    /// The checksum computed for item `i` of a compare result.
    pub(in crate::list) fn checksum(&self, i: ItemIx) -> Option<&'a Checksum> {
        self.annotations.compared().checksum_of(i)
    }
}

impl RowFacts for ListInfo<'_> {
    fn part(&self, of: TypeId) -> Option<&dyn Any> {
        let parts: [&dyn Any; 7] =
            [self.finding, self.annotations, self.browsing, self.type_ahead, self.look, self.grouping, &self.index];
        parts.into_iter().find(|part| (*part).type_id() == of)
    }

    fn tag_names_into(&self, set: TagSet, out: &mut String) {
        self.annotations.tags().names_into(out, set);
    }

    fn groups(&self) -> ShownGroups<'_> {
        ShownGroups { heads: self.grouping.heads(), starts: self.grouping.starts_ref() }
    }

    fn group_label(&self, core: &ListCore, label: GroupLabel, icons: &mut dyn ItemIcons, out: &mut String) {
        match label {
            GroupLabel::Text(label) => out.push_str(filemar_i18n::t(label)),
            GroupLabel::Size(g) => out.push_str(filemar_i18n::t(g.label())),
            GroupLabel::Date(g) => out.push_str(filemar_i18n::t(g.label())),
            GroupLabel::Tag(bit) => out.push_str(self.annotations.tags().name(bit).map_or("", |n| n.as_str())),
            GroupLabel::Duplicate(g) => {
                if let Some(group) = self.compare_result(core).and_then(|r| r.groups.get(g.index())) {
                    out.push_str(&crate::compared::group_title(&group.hash, group.files.len(), group.size));
                }
            }
            GroupLabel::Extension(id) => {
                let ty = FileType::File(id.and_then(|id| core.listing().extensions().get(id)).cloned());
                match icons.type_name(&ty) {
                    Some(name) => out.push_str(name),
                    None => type_fallback(&ty, out),
                }
            }
        }
    }
}

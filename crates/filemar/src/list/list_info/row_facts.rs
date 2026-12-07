//! The list's facts for the rows' cells ([`RowFacts`]): read from the parts [`ListInfo`] borrows.

use super::ListInfo;
use filemar_fs::listing::{FileType, GroupLabel, ItemIx};
use filemar_fs::search::LineMatch;
use filemar_fs::tags::TagSet;
use filemar_fs::usage::MediaInfo;
use filemar_view::core::ListCore;
use filemar_view::rows::{RowFacts, type_fallback};
use filemar_view::view_host::ItemIcons;
use std::fmt::Write as _;

impl RowFacts for ListInfo<'_> {
    fn result_folder(&self, _core: &ListCore, i: ItemIx, out: &mut String) {
        self.folder_label(i, out);
    }

    fn result_match(&self, i: ItemIx) -> Option<&LineMatch> {
        self.finding.results()?.match_of(i)
    }

    fn media(&self, i: ItemIx) -> Option<&MediaInfo> {
        self.annotations.facts().media(self.index, i)
    }

    fn compared_hash(&self, core: &ListCore, i: ItemIx, out: &mut String) {
        out.clear();
        if let Some(hash) = self.compare_result(core).and_then(|r| r.files.get(i.as_usize())).and_then(|f| f.hash) {
            out.push_str(&hash.short_hex(8));
            out.push('…');
        }
    }

    fn compared_checksum(&self, i: ItemIx, out: &mut String) {
        out.clear();
        if let Some(value) = self.annotations.compared().checksum_of(i) {
            let _ = write!(out, "{value}");
        }
    }

    fn tag_names_into(&self, set: TagSet, out: &mut String) {
        self.annotations.tags().names_into(out, set);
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

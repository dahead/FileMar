//! The list's facts for the rows' cells ([`RowFacts`]): read from the parts [`ListInfo`] borrows.

use super::ListInfo;
use filemar_core::tags::TagMask;
use filemar_fs::listing::{FileType, GroupLabel, ItemIx};
use filemar_fs::usage::MediaInfo;
use filemar_view::core::ListCore;
use filemar_view::rows::{RowFacts, type_fallback};
use filemar_view::view_host::ItemIcons;

impl RowFacts for ListInfo<'_> {
    fn result_folder(&self, core: &ListCore, i: ItemIx, out: &mut String) {
        out.clear();
        if let Some(parent) = self.trash_entry(core, i).and_then(|e| e.original.parent()) {
            out.push_str(&parent.to_string_lossy());
            return;
        }
        if let Some(parent) = self.tagged_path(core, i).and_then(|p| p.as_path().parent()) {
            out.push_str(&parent.to_string_lossy());
            return;
        }
        let Some(r) = self.finding.results() else { return };
        let root = r.root().path();
        out.push_str(&root.file_name().map_or_else(|| root.to_string_lossy(), |n| n.to_string_lossy()));
        let dir = r.folder_of(i);
        if !dir.is_empty() {
            out.push(std::path::MAIN_SEPARATOR);
            out.push_str(dir);
        }
    }

    fn result_match(&self, i: ItemIx) -> &str {
        self.finding.results().map_or("", |r| r.match_of(i))
    }

    fn media(&self, i: ItemIx) -> Option<&MediaInfo> {
        self.annotations.facts().media(self.index, i)
    }

    fn compared_hash(&self, core: &ListCore, i: ItemIx, out: &mut String) {
        out.clear();
        if let Some(hash) = self.compare_result(core).and_then(|r| r.files.get(i.as_usize())).and_then(|f| f.hash) {
            out.push_str(&filemar_fs::usage::to_hex(&hash[..8]));
            out.push('…');
        }
    }

    fn compared_checksum(&self, i: ItemIx, out: &mut String) {
        out.clear();
        if let Some(value) = self.annotations.compared().checksum_of(i) {
            out.push_str(value);
        }
    }

    fn tag_names_into(&self, mask: TagMask, out: &mut String) {
        self.annotations.tags().names_into(out, mask);
    }

    fn group_label(&self, core: &ListCore, label: GroupLabel, icons: &mut dyn ItemIcons, out: &mut String) {
        match label {
            GroupLabel::Text(label) => out.push_str(filemar_i18n::t(label)),
            GroupLabel::Size(g) => out.push_str(filemar_i18n::t(g.label())),
            GroupLabel::Date(g) => out.push_str(filemar_i18n::t(g.label())),
            GroupLabel::Tag(pos) => out.push_str(self.annotations.tags().name(pos.into())),
            GroupLabel::Duplicate(g) => {
                if let Some(group) = self.compare_result(core).and_then(|r| r.groups.get(g as usize)) {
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

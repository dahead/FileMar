//! The Type column: the system's name of the item's file type ("Text Document"), "Folder", or a fallback while the
//! system's name is on its way. Sorted by extension.

use super::{AutoWidth, CellCx, ColumnCell, ColumnSpec, MeasureCx, Needs, Placement, SortCx, SortValue, Widths};
use filemar_core::settings::{ColumnGroup, ColumnId};
use filemar_fs::listing::{FileType, ItemIx, SortDirection};
use filemar_i18n::tr_mark;
use filemar_ui_base::text::Align;

pub static TYPE: ColumnSpec = ColumnSpec {
    id: ColumnId::new("Type"),
    label: tr_mark!("common.type"),
    menu_label: None,
    group: ColumnGroup::Item,
    align: Align::Left,
    widths: Widths { default: 160.0, comfortable: 80.0 },
    auto: AutoWidth::Measure(widest),
    placement: Placement::LOOK,
    sort_start: SortDirection::Ascending,
    needs: Needs::NONE,
    cell: &TypeCell,
};

/// File types measured at most (a folder with more types gets the widest of these).
const MAX_TYPES: usize = 512;

struct TypeCell;

impl ColumnCell for TypeCell {
    fn text(&self, cx: &mut CellCx<'_>, out: &mut String) {
        let ty = cx.view.core.listing().file_type(cx.item);
        out.clear();
        match cx.icons.type_name(&ty) {
            Some(name) => out.push_str(name),
            None => type_fallback(&ty, out),
        }
    }

    /// The rank of the item's extension among the folder's (files without one first); for a single item only, as it
    /// counts the extensions before it.
    fn sort_value<'s>(&self, cx: &SortCx<'s>, item: ItemIx) -> SortValue<'s> {
        let rank =
            cx.listing.ext(item).map_or(0, |ext| 1 + cx.listing.extensions().iter().filter(|(_, e)| *e < ext).count());
        SortValue::Number(rank as u64)
    }

    fn sort_values<'s>(&self, cx: &SortCx<'s>, items: &[ItemIx], out: &mut Vec<SortValue<'s>>) {
        let ranks = cx.listing.extensions().ranks();
        out.extend(items.iter().map(|&i| SortValue::Number(u64::from(ranks[cx.listing[i].ext_id]))));
    }
}

/// Type text until (or if) the system names it: "Folder", "TXT File", "File".
pub fn type_fallback(ty: &FileType, out: &mut String) {
    match ty {
        FileType::Folder => out.push_str(filemar_i18n::t("list.folder")),
        FileType::File(None) => out.push_str(filemar_i18n::t("common.file")),
        FileType::File(Some(ext)) => {
            out.extend(ext.as_str().chars().flat_map(char::to_uppercase));
            out.push_str(filemar_i18n::t("list.file_suffix"));
        }
    }
}

/// The widest type name of the folder's file types and folders; names still missing are asked for (like when the
/// rows show them) and set [`MeasureCx::pending`].
fn widest(cx: &mut MeasureCx<'_>) -> f32 {
    let exts = cx.view.core.listing().extensions();
    let mut widest: f32 = 0.0;
    let files = std::iter::once(None).chain(exts.iter().map(|(_, ext)| Some(ext.clone())));
    for ty in std::iter::once(FileType::Folder).chain(files.take(MAX_TYPES).map(FileType::File)) {
        cx.text.clear();
        match cx.icons.type_name(&ty) {
            Some(n) => cx.text.push_str(n),
            None => {
                cx.pending = true;
                type_fallback(&ty, cx.text);
            }
        }
        widest = widest.max((cx.measure)(cx.text));
    }
    widest
}

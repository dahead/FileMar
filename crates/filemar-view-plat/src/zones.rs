//! The zones of the whole folder, for the progress strip, and the texts of all zone names, which the signs, the
//! strip and the overview read. Both are worked out again only when the list's order changed, and the texts also
//! when a type name for a group of "Group by" was still missing in the icon cache (it comes later).

use crate::model::ZoneName;
use filemar_fs::listing::{Row, Rows};
use filemar_i18n::t;
use filemar_view::view_cx::ViewRead;
use filemar_view::view_host::{ItemIcons, with_icons};
use gpui::App;
use std::collections::{HashMap, HashSet};

/// The signs of names starting with a digit and with anything but a letter or a digit.
const DIGITS: &str = "0–9";
const SYMBOLS: &str = "#";

/// Where a zone of the whole folder starts: the list row of its first file.
#[derive(Clone, Copy)]
pub(crate) struct ZoneStart {
    pub(crate) pos: Row,
    pub(crate) name: ZoneName,
}

/// What the zones were worked out for: the load, the shown items' version and the content's.
#[derive(Clone, Copy, PartialEq)]
struct ZonesFor {
    load: u64,
    shown: u64,
    content: u64,
}

/// The zones of the whole folder and the texts of their names.
#[derive(Default)]
pub(crate) struct FolderZones {
    starts: Vec<ZoneStart>,
    /// The names of all zones, the folders' too.
    names: HashSet<ZoneName>,
    texts: HashMap<ZoneName, String>,
    made_for: Option<ZonesFor>,
    /// A name asked the icon cache for a type name it did not have yet: the texts are written again next frame.
    texts_missed: bool,
}

impl FolderZones {
    /// The zones of the whole folder in the list's order.
    pub(crate) fn starts(&self) -> &[ZoneStart] {
        &self.starts
    }

    /// What zone `name`'s sign says (empty: nothing).
    pub(crate) fn text(&self, name: ZoneName) -> &str {
        self.texts.get(&name).map_or("", String::as_str)
    }

    /// Follows the list: the zones and their texts anew when its order changed.
    pub(crate) fn update(&mut self, vcx: &ViewRead<'_>, cx: &mut App) {
        let key = ZonesFor {
            load: vcx.core.content().load_generation(),
            shown: vcx.core.shown().version(),
            content: vcx.core.content().version(),
        };
        if self.made_for != Some(key) {
            self.made_for = Some(key);
            self.find_starts(vcx);
        } else if !self.texts_missed {
            return;
        }
        let list = vcx.core.list_id();
        let mut texts = HashMap::with_capacity(self.names.len());
        let missed = with_icons(vcx.host(), cx, |icons, _| {
            for &name in &self.names {
                let mut out = String::new();
                write_name(vcx, name, icons, &mut out);
                texts.insert(name, out);
            }
            let missed = icons.take_missed();
            if missed {
                icons.wait(list);
            }
            missed
        });
        self.texts = texts;
        self.texts_missed = missed;
    }

    /// Where the zones of the whole folder's files start, and the names of the folders' zones as well.
    fn find_starts(&mut self, vcx: &ViewRead<'_>) {
        self.starts.clear();
        self.names.clear();
        let zoning = super::zoning(vcx);
        let mut last = None;
        let view = vcx.core.shown().view();
        for pos in Rows::all(view.len()) {
            let i = view[pos];
            let name = zoning.name(vcx.core.listing(), pos, i);
            self.names.insert(name);
            if vcx.core.listing().item(i).is_dir() {
                continue;
            }
            if name != ZoneName::None && last != Some(name) {
                self.starts.push(ZoneStart { pos, name });
            }
            last = Some(name);
        }
    }
}

/// Writes what zone `name` is called into `out`: a group of "Group by" as its head in the list says it.
fn write_name(vcx: &ViewRead<'_>, name: ZoneName, icons: &mut dyn ItemIcons, out: &mut String) {
    match name {
        ZoneName::None => {}
        ZoneName::Folders => out.push_str(t("common.folders")),
        ZoneName::Letter(c) => out.push(c),
        ZoneName::Digits => out.push_str(DIGITS),
        ZoneName::Symbols => out.push_str(SYMBOLS),
        ZoneName::Year(y) => out.push_str(&y.to_string()),
        ZoneName::NoDate => out.push_str(t("plat.sign_no_date")),
        ZoneName::Ext(None) => out.push_str(t("plat.sign_no_extension")),
        ZoneName::Ext(Some(id)) => {
            if let Some(ext) = vcx.core.listing().extensions().get(id) {
                out.push('.');
                out.extend(ext.as_str().chars().flat_map(char::to_uppercase));
            }
        }
        ZoneName::Size(g) => out.push_str(t(g.label())),
        ZoneName::Group(label) => vcx.row_facts().group_label(vcx.core, label, icons, out),
    }
}

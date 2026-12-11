//! One way to bring the annotation parts up to date: [`Annotations::sync`] with what they are made from
//! ([`SyncInputs`]), called once at the start of the list's paint. Each part compares its own key and rebuilds only
//! when it changed, so a frame where nothing changed costs one key compare per part.

use super::state::Annotations;
use crate::list::Effects;
use crate::list::finding::Results;
use crate::network::NetSnapshot;
use crate::ops::clip::CutMark;
use crate::places::SharedPlaces;
use filemar_ui_base::color::RgbExt as _;
use filemar_view::core::ListCore;
use filemar_view::view_prefs::ViewPrefs;

/// What the annotations are made from, read once per sync.
pub(in crate::list) struct SyncInputs<'a> {
    pub(in crate::list) core: &'a ListCore,
    /// The clipboard's cut items.
    pub(in crate::list) cut: Option<&'a CutMark>,
    /// The search hits shown instead of the folder's items.
    pub(in crate::list) results: Option<&'a Results>,
    /// The network monitor's last check.
    pub(in crate::list) network: &'a NetSnapshot,
    /// The settings as the views read them (folder colors, the tag list) and the settings' version.
    pub(in crate::list) prefs: &'a ViewPrefs,
    pub(in crate::list) settings_version: u64,
    /// The shared places.
    pub(in crate::list) places: &'a SharedPlaces,
    /// The list sorts or groups by tags: a changed tag list sorts it again.
    pub(in crate::list) tag_order: bool,
}

impl Annotations {
    /// Brings every part up to date with `inputs`; each rebuilds only when its key changed.
    pub(in crate::list) fn sync(&mut self, inputs: &SyncInputs<'_>) -> Effects {
        self.cut.sync(inputs);
        self.places.sync_unreachable(inputs.core, &self.source, inputs.network);
        self.places.sync_cloud(inputs.core.local_folder());
        let colors = &inputs.prefs.folder_colors;
        if self.colors().outdated(colors.version(), inputs.places.version) {
            self.take_colors(inputs.core, inputs.results.is_some(), colors, inputs.places);
        }
        self.favorites.sync(inputs.settings_version, &inputs.prefs.favorites);
        let changed = self.tags.sync_list(inputs.settings_version, &inputs.prefs.tags, |t| t.color.to_rgba());
        // The tag list's names, colors or order changed the tag sets: a sort or grouping by tags follows.
        Effects::when(changed == Some(true) && inputs.tag_order, Effects::RESORT)
    }
}

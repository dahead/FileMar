//! One way to bring the annotation parts up to date: [`Annotations::sync`] with what they are made from
//! ([`SyncInputs`]), called once at the start of the list's paint. Each part compares its own key and rebuilds only
//! when it changed, so a frame where nothing changed costs one key compare per part.

use super::state::Annotations;
use crate::list::Effects;
use crate::list::finding::Results;
use crate::network::NetSnapshot;
use crate::ops::clip::CutMark;
use crate::places::Places;
use filemar_core::settings::Settings;
use filemar_ui_base::color::RgbExt as _;
use filemar_view::core::ListCore;

/// What the annotations are made from, read once per sync.
pub(in crate::list) struct SyncInputs<'a> {
    pub(in crate::list) core: &'a ListCore,
    /// The clipboard's cut items.
    pub(in crate::list) cut: Option<&'a CutMark>,
    /// The search hits shown instead of the folder's items.
    pub(in crate::list) results: Option<&'a Results>,
    /// The network monitor's last check.
    pub(in crate::list) network: &'a NetSnapshot,
    /// The settings (folder colors, the tag list) and their version.
    pub(in crate::list) settings: &'a Settings,
    pub(in crate::list) settings_version: u64,
    /// The shared places and their version.
    pub(in crate::list) places: (&'a Places, u64),
    /// The list sorts or groups by tags: a changed tag list sorts it again.
    pub(in crate::list) tag_order: bool,
}

impl Annotations {
    /// Brings every part up to date with `inputs`; each rebuilds only when its key changed.
    pub(in crate::list) fn sync(&mut self, inputs: &SyncInputs<'_>) -> Effects {
        self.cut.sync(inputs);
        self.places.sync_unreachable(inputs.core, &self.source, inputs.network);
        self.places.sync_cloud(inputs.core.local_folder());
        let colors = &inputs.settings.list.folder_colors;
        if self.colors().outdated(colors.version(), inputs.places.1) {
            self.colors_mut().take(inputs.core, inputs.results.is_some(), colors, inputs.places);
        }
        let list = inputs.settings.list.tags.as_deref().unwrap_or_default();
        let changed = self.tags.sync_list(inputs.settings_version, list, |t| t.color.to_rgba());
        // The tag list's names, colors or order changed the masks: a sort or grouping by tags follows.
        Effects::when(changed == Some(true) && inputs.tag_order, Effects::RESORT)
    }
}

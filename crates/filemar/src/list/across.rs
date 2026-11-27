//! Commands the FSN view and the metro map share, each doing them its own way: prune and unprune (the metro map
//! folds and unfolds stations) and stepping through the search's matches.

use super::FileList;
use gpui::Context;

impl FileList {
    /// Whether Prune can run: a selected or picked folder in the FSN view has subfolders shown (on the metro map:
    /// a station is unfolded).
    pub fn can_prune(&self) -> bool {
        if self.is_metro() {
            return self.read_views(|v, _| v.metro.can_fold());
        }
        self.scape_can_prune()
    }

    /// Whether Unprune can run: some folder is pruned (on the metro map: a station to unfold leaves out subfolders).
    pub fn can_unprune(&self) -> bool {
        if self.is_metro() {
            return self.read_views(|v, vcx| v.metro.can_unfold(vcx));
        }
        self.scape_can_unprune()
    }

    /// Prune: the selected (or picked) folders show none of their subfolders (on the metro map: unfolded stations
    /// fold again).
    pub fn fsn_prune(&mut self, cx: &mut Context<Self>) {
        if self.is_metro() {
            return self.with_views(cx, |v, vcx, cx| v.metro.fold(vcx, cx));
        }
        self.scape_prune(cx);
    }

    /// Unprune: the selected (or picked) pruned folders show their subfolders again (on the metro map: stations
    /// unfold to all their subfolders).
    pub fn fsn_unprune(&mut self, cx: &mut Context<Self>) {
        if self.is_metro() {
            return self.with_views(cx, |v, vcx, cx| v.metro.unfold(vcx, cx));
        }
        self.scape_unprune(cx);
    }

    /// Whether the search has a match to go to (in the FSN view or on the metro map).
    pub fn has_fsn_matches(&self) -> bool {
        self.scape_has_matches() || self.read_views(|v, vcx| v.metro.has_matches(vcx))
    }

    /// Next (`forward`) or previous match of the search, selected and brought into view.
    pub fn fsn_go_to_match(&mut self, forward: bool, cx: &mut Context<Self>) {
        if self.is_metro() {
            return self.with_views(cx, |v, vcx, cx| v.metro.go_to_match(vcx, forward, cx));
        }
        self.scape_go_to_match(forward, cx);
    }
}

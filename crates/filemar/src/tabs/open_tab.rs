//! A request to open a tab: the place, where it opens, its group, whether it is shown and the look it starts in.

use filemar_core::folder_view::Look;
use filemar_core::session::GroupId;
use filemar_fs::path::Place;

/// Whether a new tab is shown or opens in the background.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Activation {
    Front,
    Behind,
}

/// A tab to open (`Tabs::open`): shown, without a group, where the new-tab position says and in the default look
/// unless the builder methods say otherwise.
#[derive(Clone, Debug)]
pub(crate) struct OpenTab {
    pub(crate) place: Place,
    /// Its index; `None`: where the setting "new tab position" says.
    pub(crate) at: Option<usize>,
    pub(crate) group: Option<GroupId>,
    pub(crate) activation: Activation,
    /// The look its list starts in (`None`: the defaults).
    pub(crate) look: Option<Look>,
}

impl OpenTab {
    pub(crate) fn new(place: Place) -> Self {
        OpenTab { place, at: None, group: None, activation: Activation::Front, look: None }
    }

    /// Opens at index `at`.
    pub(crate) fn at(self, at: usize) -> Self {
        OpenTab { at: Some(at), ..self }
    }

    /// Opens in `group` (`None`: in none).
    pub(crate) fn in_group(self, group: Option<GroupId>) -> Self {
        OpenTab { group, ..self }
    }

    /// Opens in the background.
    pub(crate) fn behind(self) -> Self {
        OpenTab { activation: Activation::Behind, ..self }
    }

    /// Starts in `look`.
    pub(crate) fn with_look(self, look: Option<Look>) -> Self {
        OpenTab { look, ..self }
    }
}

//! What filemar keeps besides the settings the user made: traces of what the user did and files that make it
//! faster ([`KeptData`]). The settings window lists the kinds and clears the chosen ones ([`KeptChoice`]), each
//! always as a whole. The kinds are named here; who holds a kind's data clears it.

use filemar_i18n::tr_mark;
use std::collections::BTreeSet;

/// A kind of data filemar keeps and can clear.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum KeptData {
    /// The folders visited last, the files opened last and the windows closed last.
    History,
    /// The widths the user gave the columns of single folders.
    ColumnWidths,
    /// What the special views made to be faster: the stills of videos and the waveforms of tracks.
    ViewData,
    /// What was found out about this computer once (the graphics card, the UI font); found out again at the next
    /// start.
    MachineFacts,
    /// The thumbnails on disk, a cache other programs may share.
    Thumbnails,
    /// The looks the user saved for folders.
    FolderViews,
    /// The index of the items carrying tags; the tags in the files stay, and the index learns them again from
    /// every folder that is read.
    TagIndex,
}

impl KeptData {
    /// Every kind, in the order the settings window lists them.
    pub const ALL: [KeptData; 7] = [
        KeptData::History,
        KeptData::ColumnWidths,
        KeptData::ViewData,
        KeptData::MachineFacts,
        KeptData::Thumbnails,
        KeptData::FolderViews,
        KeptData::TagIndex,
    ];

    /// The kind's name, a message id.
    pub fn label(self) -> &'static str {
        match self {
            KeptData::History => tr_mark!("clear.history"),
            KeptData::ColumnWidths => tr_mark!("clear.column_widths"),
            KeptData::ViewData => tr_mark!("clear.view_data"),
            KeptData::MachineFacts => tr_mark!("clear.machine_facts"),
            KeptData::Thumbnails => tr_mark!("clear.thumbnails"),
            KeptData::FolderViews => tr_mark!("clear.folder_views"),
            KeptData::TagIndex => tr_mark!("clear.tag_index"),
        }
    }

    /// What clearing the kind removes and what follows from it, a message id.
    pub fn help(self) -> &'static str {
        match self {
            KeptData::History => tr_mark!("clear.history_help"),
            KeptData::ColumnWidths => tr_mark!("clear.column_widths_help"),
            KeptData::ViewData => tr_mark!("clear.view_data_help"),
            KeptData::MachineFacts => tr_mark!("clear.machine_facts_help"),
            KeptData::Thumbnails => tr_mark!("clear.thumbnails_help"),
            KeptData::FolderViews => tr_mark!("clear.folder_views_help"),
            KeptData::TagIndex => tr_mark!("clear.tag_index_help"),
        }
    }

    /// Whether the kind is chosen before the user chose: the ones whose loss costs nothing but a moment. Not the
    /// thumbnails other programs share, the looks the user saved on purpose and the tag index, without which the
    /// tags' item lists stay empty until the folders were read again.
    pub fn chosen_at_first(self) -> bool {
        match self {
            KeptData::History | KeptData::ColumnWidths | KeptData::ViewData | KeptData::MachineFacts => true,
            KeptData::Thumbnails | KeptData::FolderViews | KeptData::TagIndex => false,
        }
    }
}

/// The kinds chosen for clearing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeptChoice(BTreeSet<KeptData>);

impl KeptChoice {
    /// The choice the settings window starts with, among the kinds `offered`.
    pub fn at_first(offered: impl IntoIterator<Item = KeptData>) -> KeptChoice {
        KeptChoice(offered.into_iter().filter(|kind| kind.chosen_at_first()).collect())
    }

    /// Every kind of `offered`.
    pub fn all(offered: impl IntoIterator<Item = KeptData>) -> KeptChoice {
        KeptChoice(offered.into_iter().collect())
    }

    pub fn has(&self, kind: KeptData) -> bool {
        self.0.contains(&kind)
    }

    /// Takes `kind` in if it is out, and out if it is in.
    pub fn toggle(&mut self, kind: KeptData) {
        if !self.0.remove(&kind) {
            self.0.insert(kind);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The chosen kinds, in the order the settings window lists them.
    pub fn kinds(&self) -> impl Iterator<Item = KeptData> + '_ {
        self.0.iter().copied()
    }
}

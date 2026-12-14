//! What a tab is: a folder tab (a folder or virtual folder in a file list, maybe with shells beside or below it),
//! the jobs view, or a shell tab (shells only). The kind follows from the tab's state – its place and how its
//! shells are laid out – and decides what the tab shows, where it can be found by its place and which of the
//! window's bars and panes have something to act on.

/// The kind of a tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TabKind {
    /// A folder or virtual folder (search, tag, trash, compare result, …) in a file list.
    Folder,
    /// The jobs view: every file operation of the process, in place of a file list.
    Jobs,
    /// Only the tab's shells; its place is the folder its active shell was last in.
    Shells,
}

impl TabKind {
    /// The tab shows a file list: the filter, the search, the command bar and dropped files act on it.
    pub(crate) fn shows_list(self) -> bool {
        match self {
            TabKind::Folder => true,
            TabKind::Jobs | TabKind::Shells => false,
        }
    }

    /// The tab shows its place: a tab showing a moved folder follows it, a request for the place finds the tab,
    /// and the title is the place's name. A shell tab's place only tracks its shell.
    pub(crate) fn shows_place(self) -> bool {
        match self {
            TabKind::Folder | TabKind::Jobs => true,
            TabKind::Shells => false,
        }
    }
}

//! What a command works on ([`Scope`]): a column of the command table, the one answer the window's rules read for
//! which keys a pane takes and what is off while the tab shows no list.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scope {
    /// The items the user picked: the list's selection (or what its view picked), or a row of the navigation pane.
    /// While the pane has the keyboard, the command's key acts on the pane's row and never reaches the list.
    Items,
    /// The list or the folder it shows: new items, the look, sorting, the filter, the tools on the folder.
    Folder,
    /// The window, its tabs, panes and settings: works whatever the tab shows.
    Window,
}

impl Scope {
    /// Off while the tab shows no list (the jobs view, a shell tab).
    pub(crate) fn needs_list(self) -> bool {
        match self {
            Scope::Items | Scope::Folder => true,
            Scope::Window => false,
        }
    }
}

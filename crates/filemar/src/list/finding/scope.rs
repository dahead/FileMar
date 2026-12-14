//! What the search box does with its text ([`Scope`]): filter the shown folder, search names below it, or search file
//! contents in it or below it. The subfolders button is part of the scope, not a second setting beside it.

use crate::commands::Cmd;
use filemar_core::navigation::SearchScope;
use filemar_i18n::t;

/// What the search box does with its text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum Scope {
    /// Filter the shown folder (live, per keystroke).
    #[default]
    Folder,
    /// Find items by name in all subfolders.
    Names,
    /// Find files containing the text, in the shown folder and, with `subfolders`, below it.
    Contents { subfolders: bool },
}

impl Scope {
    /// The choices of the box's menu, in their order (a content search as chosen keeps the subfolders button, see
    /// [`Self::choose`]).
    pub(crate) const CHOICES: [Scope; 3] = [Scope::Folder, Scope::Names, Scope::Contents { subfolders: true }];

    /// The scope the box starts with: names below the folder, or this folder filtered.
    pub(crate) fn initial(subfolders: bool) -> Scope {
        if subfolders { Scope::Names } else { Scope::Folder }
    }

    /// Whether the subfolders button is on: the names search always searches below the folder, the filter never.
    pub(crate) fn subfolders(self) -> bool {
        match self {
            Scope::Folder => false,
            Scope::Names => true,
            Scope::Contents { subfolders } => subfolders,
        }
    }

    /// The scope with the subfolders button switched to `on`: names are searched below the folder or this folder is
    /// filtered; a content search keeps its kind.
    pub(crate) fn with_subfolders(self, on: bool) -> Scope {
        match self {
            Scope::Contents { .. } => Scope::Contents { subfolders: on },
            Scope::Folder | Scope::Names => Scope::initial(on),
        }
    }

    /// `choice` (from the menu or a command) taking the place of this scope: a content search keeps the subfolders
    /// button as it is now.
    pub(crate) fn choose(self, choice: Scope) -> Scope {
        match choice {
            Scope::Contents { .. } => Scope::Contents { subfolders: self.subfolders() },
            Scope::Folder | Scope::Names => choice,
        }
    }

    /// Whether this is the menu's `choice` (a content search with or without subfolders).
    pub(crate) fn is(self, choice: Scope) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&choice)
    }

    pub(crate) fn is_contents(self) -> bool {
        matches!(self, Scope::Contents { .. })
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Scope::Folder => t("common.this_folder"),
            Scope::Names => t("common.subfolders"),
            Scope::Contents { .. } => t("list.file_contents"),
        }
    }

    /// The text the empty box shows.
    pub(crate) fn placeholder(self) -> &'static str {
        match self {
            Scope::Folder => t("find.filter_placeholder"),
            Scope::Names => t("common.search_subfolders"),
            Scope::Contents { .. } => t("common.search_file_contents"),
        }
    }

    /// The command that focuses the box in this scope.
    pub(crate) fn command(self) -> Cmd {
        match self {
            Scope::Folder => Cmd::Filter,
            Scope::Names => Cmd::SearchSubfolders,
            Scope::Contents { .. } => Cmd::SearchContents,
        }
    }

    /// How a search in this scope looks, as a step of the history keeps it (`None`: the filter, no search).
    pub(crate) fn search(self) -> Option<SearchScope> {
        match self {
            Scope::Folder => None,
            Scope::Names => Some(SearchScope::Names),
            Scope::Contents { subfolders } => Some(SearchScope::Contents { subfolders }),
        }
    }

    /// The scope of a search step of the history.
    pub(crate) fn of_search(scope: SearchScope) -> Scope {
        match scope {
            SearchScope::Names => Scope::Names,
            SearchScope::Contents { subfolders } => Scope::Contents { subfolders },
        }
    }

    /// The scope a search command focuses (`None`: not a search command); see [`Self::choose`].
    pub(crate) fn of(cmd: Cmd) -> Option<Scope> {
        Scope::CHOICES.into_iter().find(|s| s.command() == cmd)
    }
}

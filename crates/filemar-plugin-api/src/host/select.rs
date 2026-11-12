//! [`Host`]'s selection of API 0.5: selecting items of any list and reading the selection of one or every list.

use super::info::owned;
use super::{Error, Host, ListRef, Pane, check, strs};
use crate::abi::elements;
use crate::abi::{self, FmSelect, FmSelectionInfo, FmStatus, FmStr, FmStrList};
use std::ffi::c_void;

/// How [`Select`] changes the selection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum SelectMode {
    /// The matched items become the selection.
    #[default]
    Replace = abi::SELECT_REPLACE,
    Add = abi::SELECT_ADD,
    Remove = abi::SELECT_REMOVE,
    Toggle = abi::SELECT_TOGGLE,
}

/// Which items [`Select`] matches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectItems<'a> {
    /// The items with these full paths.
    Paths(&'a [&'a str]),
    /// Every item the list shows.
    All,
    /// Clears the selection (the mode is ignored).
    None,
    /// Inverts the selection (the mode is ignored).
    Invert,
    /// The items whose names match wildcard patterns separated by `;` (`"*.jpg;*.png"`).
    Pattern(&'a str),
}

/// A selection request; see [`crate::abi::FmSelect`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Select<'a> {
    pub list: ListRef<'a>,
    /// The folder the list must show; `None`: whatever it shows.
    pub folder: Option<&'a str>,
    pub mode: SelectMode,
    pub items: SelectItems<'a>,
    /// Full path of the item to focus and scroll to; `None`: unchanged (replacing: the first matched item).
    pub focus: Option<&'a str>,
}

impl<'a> Select<'a> {
    /// Replaces the selection of the focused list with the items at `paths`.
    pub fn paths(paths: &'a [&'a str]) -> Select<'a> {
        Select {
            list: ListRef::ACTIVE,
            folder: None,
            mode: SelectMode::Replace,
            items: SelectItems::Paths(paths),
            focus: None,
        }
    }

    /// Calls `f` with the raw request; everything it points to lives for the call.
    pub(crate) fn with_raw<R>(&self, f: impl FnOnce(&FmSelect) -> R) -> R {
        let (what, paths, pattern) = match self.items {
            SelectItems::Paths(p) => (abi::SELECT_PATHS, p, ""),
            SelectItems::All => (abi::SELECT_ALL, &[][..], ""),
            SelectItems::None => (abi::SELECT_NONE, &[][..], ""),
            SelectItems::Invert => (abi::SELECT_INVERT, &[][..], ""),
            SelectItems::Pattern(p) => (abi::SELECT_PATTERN, &[][..], p),
        };
        let paths = strs(paths);
        f(&FmSelect {
            size: size_of::<FmSelect>(),
            list: self.list.raw(),
            folder: FmStr::new(self.folder.unwrap_or("")),
            mode: self.mode as u32,
            what,
            paths: FmStrList::new(&paths),
            pattern: FmStr::new(pattern),
            focus: FmStr::new(self.focus.unwrap_or("")),
        })
    }
}

/// The selection of one list; see [`crate::abi::FmSelectionInfo`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SelectionInfo {
    pub window: String,
    /// For the second list: its window's active tab.
    pub tab: u64,
    /// [`Pane::Tab`] or [`Pane::Second`].
    pub pane: Pane,
    pub folder: String,
    /// Full paths, in the shown order.
    pub paths: Vec<String>,
    pub focused: Option<String>,
    /// The list that has the focus in the window the user works in.
    pub active: bool,
}

impl Host {
    /// Selects items of a list and returns how many matched. Blocks until filemar answered; while the list loads
    /// (e.g. right after [`Host::navigate`]) until the load is done, at most [`crate::abi::QUERY_TIMEOUT_MS`].
    pub fn select(&self, select: &Select<'_>) -> Result<u64, Error> {
        let mut matched = 0u64;
        // SAFETY: valid table; the request and `matched` live for the call.
        check(select.with_raw(|raw| unsafe { (self.api.select)(self.api.host, raw, &mut matched) }))?;
        Ok(matched)
    }

    /// The selection of a list. Blocks until filemar answered.
    pub fn selection(&self, list: &ListRef<'_>) -> Result<SelectionInfo, Error> {
        let raw = list.raw();
        let mut out: Option<Vec<SelectionInfo>> = None;
        // SAFETY: valid table; `raw` and `out` outlive the call, `out` is what `selections_sink` writes to.
        check(unsafe { (self.api.get_selection)(self.api.host, &raw, (&raw mut out).cast(), selections_sink) })?;
        out.and_then(|mut s| s.pop()).ok_or(Error(FmStatus::FAILED))
    }

    /// The selections of every list (each tab of each window, each shown second list). Blocks.
    pub fn selections(&self) -> Result<Vec<SelectionInfo>, Error> {
        let mut out: Option<Vec<SelectionInfo>> = None;
        // SAFETY: as `selection`.
        check(unsafe { (self.api.get_selections)(self.api.host, (&raw mut out).cast(), selections_sink) })?;
        out.ok_or(Error(FmStatus::FAILED))
    }
}

/// Copies selections into `*user` (an `Option<Vec<SelectionInfo>>`).
pub(crate) unsafe extern "C" fn selections_sink(user: *mut c_void, selections: *const FmSelectionInfo, count: usize) {
    // SAFETY: `user` is the caller's `Option<Vec<SelectionInfo>>`; the host keeps the selections valid for the call.
    unsafe {
        let Some(selections) = elements(selections, count) else { return };
        let selections = selections
            .map(|s| SelectionInfo {
                window: owned(s.window),
                tab: s.tab,
                pane: Pane::from_raw(s.pane),
                folder: owned(s.folder),
                paths: s.paths.as_slice().iter().map(|&p| owned(p)).collect(),
                focused: Some(owned(s.focused)).filter(|f| !f.is_empty()),
                active: s.active != 0,
            })
            .collect();
        *user.cast::<Option<Vec<SelectionInfo>>>() = Some(selections);
    }
}

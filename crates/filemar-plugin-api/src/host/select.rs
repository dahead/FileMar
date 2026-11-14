//! [`Host`]'s selection of API 0.5: selecting items of any list and reading the selection of one or every list.

use super::info::owned;
use super::{Error, Host, ListRef, Pane, check, strs};
use crate::abi::elements;
use crate::abi::{self, FmSelect, FmSelectItems, FmSelectPattern, FmSelectionInfo, FmStatus, FmStr, FmStrList};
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

/// Which list a selection of API 0.9 changes and what it must show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SelectIn<'a> {
    pub list: ListRef<'a>,
    /// What the list must show (a folder's path, the path of a container of nodes); `None`: whatever it shows.
    pub folder: Option<&'a str>,
    pub mode: SelectMode,
}

impl Host {
    /// Selects the items of a list that `paths` name (full paths, paths of nodes) and returns how many matched;
    /// `focus`: the item to focus and scroll to. This and the calls below block until filemar answered; while the
    /// list loads (e.g. right after [`Host::navigate`]) until the load is done.
    pub fn select_items(&self, within: &SelectIn<'_>, paths: &[&str], focus: Option<&str>) -> Result<u64, Error> {
        let paths = strs(paths);
        let raw = FmSelectItems {
            size: size_of::<FmSelectItems>(),
            list: within.list.raw(),
            folder: FmStr::new(within.folder.unwrap_or("")),
            mode: within.mode as u32,
            paths: FmStrList::new(&paths),
            focus: FmStr::new(focus.unwrap_or("")),
        };
        let mut matched = 0;
        // SAFETY: valid table; the request, its list and `matched` live for the call.
        check(unsafe { (self.api.select_items)(self.api.host, &raw, &mut matched) })?;
        Ok(matched)
    }

    /// Selects the items whose names match wildcard patterns separated by `;` (`"*.jpg;*.png"`).
    pub fn select_pattern(&self, within: &SelectIn<'_>, pattern: &str) -> Result<u64, Error> {
        let raw = FmSelectPattern {
            size: size_of::<FmSelectPattern>(),
            list: within.list.raw(),
            folder: FmStr::new(within.folder.unwrap_or("")),
            mode: within.mode as u32,
            pattern: FmStr::new(pattern),
        };
        let mut matched = 0;
        // SAFETY: as `select_items`.
        check(unsafe { (self.api.select_pattern)(self.api.host, &raw, &mut matched) })?;
        Ok(matched)
    }

    /// Selects every item the list shows.
    pub fn select_all(&self, list: &ListRef<'_>) -> Result<u64, Error> {
        let mut matched = 0;
        // SAFETY: valid table; the reference and `matched` live for the call.
        check(unsafe { (self.api.select_all)(self.api.host, &list.raw(), &mut matched) })?;
        Ok(matched)
    }

    /// Clears the list's selection.
    pub fn select_none(&self, list: &ListRef<'_>) -> Result<(), Error> {
        // SAFETY: valid table; the reference lives for the call.
        check(unsafe { (self.api.select_none)(self.api.host, &list.raw()) })
    }

    /// Inverts the list's selection and returns the number of items the list shows.
    pub fn select_invert(&self, list: &ListRef<'_>) -> Result<u64, Error> {
        let mut matched = 0;
        // SAFETY: as `select_all`.
        check(unsafe { (self.api.select_invert)(self.api.host, &list.raw(), &mut matched) })?;
        Ok(matched)
    }

    /// API 0.8: selects items of a list and returns how many matched. Blocks until filemar answered; while the list loads
    /// (e.g. right after [`Host::navigate`]) until the load is done.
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

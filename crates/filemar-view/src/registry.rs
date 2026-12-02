//! The views by registration (plugin registry): each view gives one [`ViewSpec`] – its id, its modes with their
//! texts and places in the View menu, how its state is made – and the app lists the specs once. The menus, the
//! toolbar, the settings and the list read the modes from here; a tab's list keeps the views' states in
//! [`ViewSlots`], made on first use.

use crate::settings_rows::SettingsSpec;
use crate::view_cmd::{ViewCmd, ViewCmdSpec};
use crate::view_link::ViewId;
use crate::view_roles::ListView;
use filemar_core::settings::ModeId;
use std::any::TypeId;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;

/// One mode of a view as the View menu shows it.
pub struct ModeSpec {
    pub mode: ModeId,
    /// Its name, a message id.
    pub label: &'static str,
    /// The View menu's submenu it stands in (a message id); `None`: in the menu itself.
    pub submenu: Option<&'static str>,
    /// The part of the submenu (a separator divides the parts).
    pub part: u8,
}

/// A view: its id, its modes in menu order, and how its state is made.
pub struct ViewSpec {
    pub id: ViewId,
    pub modes: &'static [ModeSpec],
    /// Its own commands, in View menu order.
    pub commands: &'static [ViewCmdSpec],
    /// A new state, made when the view is first used in a tab.
    pub make: fn() -> Box<dyn ListView>,
    /// The state read while the view was never used in a tab ([`empty_of`]).
    pub empty: fn() -> &'static dyn ListView,
    /// Its section of a look belongs to the folder shown (the timeline's unit: another folder spans another time):
    /// a tab browsing on to a folder without a saved look drops it.
    pub folder_look: bool,
    /// The user walks through the view from folder to folder (the landscape): browsing keeps it shown instead of
    /// taking a folder's saved look's view.
    pub stays_on_browse: bool,
    /// The view marks what type-ahead collects (beams, light, faded stations): the marks go out when it expires, so
    /// the list repaints then.
    pub marks_type_ahead: bool,
    /// The modes in which the view keeps every item while the list filters and marks the matches itself (the FSN
    /// view's beams); in the others the list's shown items are the matches.
    pub filter_marks: &'static [ModeId],
    /// What the view does with the items selected below the folder (the deep selection).
    pub deep: DeepUse,
    /// Its rows on the settings pages, if it has settings there.
    pub settings: Option<SettingsSpec>,
}

/// How a view treats the deep selection (items selected below the shown folder).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DeepUse {
    /// Switching to the view clears it.
    Drops,
    /// The view keeps it while shown (the classic views list it).
    Keeps,
    /// The view selects items below the folder: it keeps it, and the status bar's count of it shows the view again.
    Makes,
}

/// The registered views, in menu order.
pub struct ViewRegistry {
    specs: &'static [ViewSpec],
}

impl ViewRegistry {
    pub const fn new(specs: &'static [ViewSpec]) -> Self {
        Self { specs }
    }

    pub fn specs(&self) -> &'static [ViewSpec] {
        self.specs
    }

    /// Every mode of every view, in menu order.
    pub fn modes(&self) -> impl Iterator<Item = &'static ModeSpec> {
        self.specs.iter().flat_map(|s| s.modes.iter())
    }

    /// Every view's own commands, in menu order (a command two views answer is declared by one of them).
    pub fn commands(&self) -> impl Iterator<Item = &'static ViewCmdSpec> {
        self.specs.iter().flat_map(|s| s.commands.iter())
    }

    /// The declaration of command `cmd`.
    pub fn command(&self, cmd: ViewCmd) -> Option<&'static ViewCmdSpec> {
        self.commands().find(|c| c.cmd == cmd)
    }

    /// The position of the view that shows `mode`.
    pub fn index_of(&self, mode: ModeId) -> Option<usize> {
        self.specs.iter().position(|s| s.modes.iter().any(|m| m.mode == mode))
    }

    /// `mode` if a view shows it, else the details view (an id from a file of a later version, or of a view gone).
    pub fn known(&self, mode: ModeId) -> ModeId {
        if self.index_of(mode).is_some() { mode } else { ModeId::DETAILS }
    }

    /// The view of `mode`'s treatment of the deep selection (a mode no view shows drops it).
    pub fn deep_use(&self, mode: ModeId) -> DeepUse {
        self.index_of(mode).map_or(DeepUse::Drops, |ix| self.specs[ix].deep)
    }

    /// The first mode of the view that makes deep selections ([`DeepUse::Makes`]).
    pub fn deep_maker(&self) -> Option<ModeId> {
        self.specs.iter().find(|s| s.deep == DeepUse::Makes).and_then(|s| s.modes.first()).map(|m| m.mode)
    }

    /// Whether browsing keeps `mode` shown ([`ViewSpec::stays_on_browse`]).
    pub fn stays_on_browse(&self, mode: ModeId) -> bool {
        self.index_of(mode).is_some_and(|ix| self.specs[ix].stays_on_browse)
    }

    /// Whether the view of `mode` marks what type-ahead collects ([`ViewSpec::marks_type_ahead`]).
    pub fn marks_type_ahead(&self, mode: ModeId) -> bool {
        self.index_of(mode).is_some_and(|ix| self.specs[ix].marks_type_ahead)
    }

    /// Whether the view of `mode` marks the filter's matches itself there ([`ViewSpec::filter_marks`]).
    pub fn filter_marks(&self, mode: ModeId) -> bool {
        self.index_of(mode).is_some_and(|ix| self.specs[ix].filter_marks.contains(&mode))
    }

    /// The position of the view with id `id`.
    pub fn index_of_id(&self, id: ViewId) -> Option<usize> {
        self.specs.iter().position(|s| s.id == id)
    }
}

/// The registry of the process, installed once at the start ([`install`]): a process-wide static because the command
/// table and the settings read the modes without a context, as `filemar_platform::current()` is read.
static REGISTRY: OnceLock<&'static ViewRegistry> = OnceLock::new();

/// Installs the views of the process; called once, before any window opens.
pub fn install(registry: &'static ViewRegistry) {
    let _ = REGISTRY.set(registry);
}

/// The views of the process. Panics before [`install`]: the start installs them before anything reads them.
pub fn registry() -> &'static ViewRegistry {
    REGISTRY.get().expect("the views are installed at the start")
}

/// A new state of view type `T` ([`ViewSpec::make`]).
pub fn make_of<T: ListView + Default + 'static>() -> Box<dyn ListView> {
    Box::<T>::default()
}

/// The shared empty state of view type `T`, read while a tab never used the view (the list lives on the UI thread;
/// the states have no interior mutability, so reading it is reading a new state). Made once per type and thread.
pub fn empty_of<T: ListView + Default + 'static>() -> &'static dyn ListView {
    thread_local!(static EMPTIES: RefCell<HashMap<TypeId, &'static dyn ListView>> = RefCell::default());
    EMPTIES.with(|e| *e.borrow_mut().entry(TypeId::of::<T>()).or_insert_with(|| Box::leak(Box::<T>::default())))
}

/// The views' states of one list, by registry position: made on first use, so a tab that never showed a view holds
/// none of its state, and a view that was left keeps its state (switching back needs no new scan).
pub struct ViewSlots {
    slots: Vec<Option<Box<dyn ListView>>>,
    /// The views left since the last paint, one bit per registry position.
    left: u64,
}

impl ViewSlots {
    pub fn new(registry: &ViewRegistry) -> Self {
        Self { slots: registry.specs().iter().map(|_| None).collect(), left: 0 }
    }

    /// The state of view `ix`, made if it was not.
    pub fn view_mut(&mut self, ix: usize) -> &mut dyn ListView {
        &mut **self.slots[ix].get_or_insert_with(|| (registry().specs()[ix].make)())
    }

    /// The state of view `ix` if it was made.
    pub fn view_made(&mut self, ix: usize) -> Option<&mut dyn ListView> {
        self.slots[ix].as_mut().map(|view| &mut **view as &mut dyn ListView)
    }

    /// The state of view `ix` for reading (one not made reads as empty).
    pub fn view(&self, ix: usize) -> &dyn ListView {
        match self.slots[ix].as_deref() {
            Some(view) => view,
            None => (registry().specs()[ix].empty)(),
        }
    }

    /// View `old` was left for `new`: `old` is left at the next paint, `new` (entered again before it) is not.
    pub fn mark_left(&mut self, old: usize, new: usize) {
        self.left = (self.left | 1 << old) & !(1 << new);
    }

    /// The views left since the last paint (registry positions); forgotten here.
    pub fn take_left(&mut self) -> impl Iterator<Item = usize> + use<> {
        let left = std::mem::take(&mut self.left);
        (0..64).filter(move |ix| left & 1 << ix != 0)
    }
}

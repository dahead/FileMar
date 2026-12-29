//! The enumerations the settings choose from: views and their modes, theme, motion, address bar, tab
//! position and terminal placement.
//! A leaf below `settings`, `folder_view` and `zoom`; `settings` re-exports it.

use filemar_i18n::{Choice, tr_mark};
use serde::{Deserialize, Serialize};

/// A view mode's stable id, stored by this name in the settings and the folders' looks ("Details", "Landscape"). The
/// views register their modes (`filemar-view`'s registry); core names only the classic views' five
/// ([`ClassicMode`]), which its icon sizes and zoom steps belong to. An id read from a file is interned: one copy per
/// distinct id for the process.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ModeId(&'static str);

impl ModeId {
    /// A view's mode named `id` (its stored name).
    pub const fn new(id: &'static str) -> Self {
        Self(id)
    }

    pub fn as_str(self) -> &'static str {
        self.0
    }

    /// The classic view this mode is, if it is one.
    pub fn classic(self) -> Option<ClassicMode> {
        ClassicMode::ALL.into_iter().find(|m| m.id() == self)
    }

    /// At most this many distinct ids that are no classic mode are interned; any further one reads as the details
    /// view, which is what a mode no view shows becomes anyway.
    const MAX_INTERNED: usize = 64;

    /// `id` as a mode: the classic ones without a copy, any other interned up to [`Self::MAX_INTERNED`]. The copies
    /// are leaked, as a mode is `Copy` and compared as `&'static str` with the views' constants.
    pub fn intern(id: &str) -> Self {
        if let Some(mode) = ClassicMode::ALL.into_iter().find(|m| m.id().0 == id) {
            return mode.id();
        }
        static IDS: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
        let mut ids = IDS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(known) = ids.iter().find(|known| **known == id) {
            return Self(known);
        }
        if ids.len() >= Self::MAX_INTERNED {
            return ClassicMode::Details.id();
        }
        let leaked: &'static str = Box::leak(id.to_owned().into_boxed_str());
        ids.push(leaked);
        Self(leaked)
    }
}

impl Default for ModeId {
    fn default() -> Self {
        ClassicMode::default().id()
    }
}

impl From<ClassicMode> for ModeId {
    fn from(mode: ClassicMode) -> Self {
        mode.id()
    }
}

impl Serialize for ModeId {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.0)
    }
}

impl<'de> Deserialize<'de> for ModeId {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let id = std::borrow::Cow::<'de, str>::deserialize(d)?;
        Ok(Self::intern(&id))
    }
}

/// The classic views' modes, which the list paints itself: details, list, tiles and two icon sizes. The details
/// view is the default and what a mode no view shows becomes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ClassicMode {
    #[default]
    Details,
    List,
    Tiles,
    MediumIcons,
    LargeIcons,
}

impl ClassicMode {
    /// In menu order.
    pub const ALL: [ClassicMode; 5] = [
        ClassicMode::Details,
        ClassicMode::List,
        ClassicMode::Tiles,
        ClassicMode::MediumIcons,
        ClassicMode::LargeIcons,
    ];

    /// Its mode id, the name it is stored by.
    pub const fn id(self) -> ModeId {
        ModeId(match self {
            ClassicMode::Details => "Details",
            ClassicMode::List => "List",
            ClassicMode::Tiles => "Tiles",
            ClassicMode::MediumIcons => "MediumIcons",
            ClassicMode::LargeIcons => "LargeIcons",
        })
    }

    /// Whether items are rows with columns under a header (the details view): only such a view has its columns
    /// sized to fit.
    pub fn shows_columns(self) -> bool {
        match self {
            ClassicMode::Details => true,
            ClassicMode::List | ClassicMode::Tiles | ClassicMode::MediumIcons | ClassicMode::LargeIcons => false,
        }
    }
}

/// A view's stable id ("timeline", "classic"): the address of its worker messages, the key of its sections of the
/// settings and of a folder's look, and its id in the view registry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ViewId(&'static str);

impl ViewId {
    /// The classic views ([`ClassicMode`]), whose section of a look holds zoom, columns and widths.
    pub const CLASSIC: ViewId = ViewId("classic");

    pub const fn new(id: &'static str) -> Self {
        Self(id)
    }

    /// The name its sections are stored under.
    pub fn as_str(self) -> &'static str {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
    Graphite,
    Midnight,
    Slate,
    Sand,
    Sage,
    Cyberpunk,
    Neon,
    Miami,
    Gotham,
    Phosphor,
    Blueprint,
    Forest,
    Espresso,
    Abyss,
    Dusk,
    Contrast,
    Ink,
    Rose,
    Citrus,
    Orange,
    Raspberry,
    Lagoon,
    Sky,
    Lilac,
    Ember,
    Bordeaux,
    Aubergine,
    Amber,
    Aurora,
    Olive,
    Concrete,
    Lcd,
    Grayscale,
    Terracotta,
}

impl Choice for Theme {
    /// Light and Dark first, then the dark themes, then the light ones.
    const ALL: &'static [Theme] = &[
        Theme::System,
        Theme::Light,
        Theme::Dark,
        Theme::Graphite,
        Theme::Midnight,
        Theme::Slate,
        Theme::Dusk,
        Theme::Blueprint,
        Theme::Abyss,
        Theme::Forest,
        Theme::Phosphor,
        Theme::Espresso,
        Theme::Gotham,
        Theme::Cyberpunk,
        Theme::Neon,
        Theme::Miami,
        Theme::Ember,
        Theme::Bordeaux,
        Theme::Aubergine,
        Theme::Amber,
        Theme::Aurora,
        Theme::Olive,
        Theme::Contrast,
        Theme::Sand,
        Theme::Sage,
        Theme::Ink,
        Theme::Citrus,
        Theme::Orange,
        Theme::Raspberry,
        Theme::Rose,
        Theme::Lilac,
        Theme::Sky,
        Theme::Lagoon,
        Theme::Concrete,
        Theme::Lcd,
        Theme::Grayscale,
        Theme::Terracotta,
    ];

    fn label(self) -> &'static str {
        match self {
            Theme::System => tr_mark!("theme.use_system_setting"),
            Theme::Light => tr_mark!("theme.light"),
            Theme::Dark => tr_mark!("theme.dark"),
            Theme::Graphite => tr_mark!("theme.graphite_dark"),
            Theme::Midnight => tr_mark!("theme.midnight_dark"),
            Theme::Slate => tr_mark!("theme.slate_dark"),
            Theme::Sand => tr_mark!("theme.sand_light"),
            Theme::Sage => tr_mark!("theme.sage_light"),
            Theme::Cyberpunk => tr_mark!("theme.cyberpunk_dark"),
            Theme::Neon => tr_mark!("theme.neon_dark"),
            Theme::Miami => tr_mark!("theme.miami_dark"),
            Theme::Gotham => tr_mark!("theme.gotham_dark"),
            Theme::Phosphor => tr_mark!("theme.phosphor_dark"),
            Theme::Blueprint => tr_mark!("theme.blueprint_dark"),
            Theme::Forest => tr_mark!("theme.forest_dark"),
            Theme::Espresso => tr_mark!("theme.espresso_dark"),
            Theme::Abyss => tr_mark!("theme.abyss_dark"),
            Theme::Dusk => tr_mark!("theme.dusk_dark"),
            Theme::Contrast => tr_mark!("theme.high_contrast_dark"),
            Theme::Ink => tr_mark!("theme.ink_light"),
            Theme::Rose => tr_mark!("theme.rose_light"),
            Theme::Citrus => tr_mark!("theme.citrus_light"),
            Theme::Orange => tr_mark!("theme.orange_light"),
            Theme::Raspberry => tr_mark!("theme.raspberry_light"),
            Theme::Lagoon => tr_mark!("theme.lagoon_light"),
            Theme::Sky => tr_mark!("theme.sky_light"),
            Theme::Lilac => tr_mark!("theme.lilac_light"),
            Theme::Ember => tr_mark!("theme.ember_dark"),
            Theme::Bordeaux => tr_mark!("theme.bordeaux_dark"),
            Theme::Aubergine => tr_mark!("theme.aubergine_dark"),
            Theme::Amber => tr_mark!("theme.amber_dark"),
            Theme::Aurora => tr_mark!("theme.aurora_dark"),
            Theme::Olive => tr_mark!("theme.olive_dark"),
            Theme::Concrete => tr_mark!("theme.concrete_light"),
            Theme::Lcd => tr_mark!("theme.lcd_light"),
            Theme::Grayscale => tr_mark!("theme.grayscale_light"),
            Theme::Terracotta => tr_mark!("theme.terracotta_light"),
        }
    }
}

/// Reduced motion: skip functional animations (tab sliding, collapsing groups) and jump to the end state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReduceMotion {
    /// On when the CPU renderer runs on a machine without a real GPU (VM, remote desktop).
    #[default]
    Automatic,
    On,
    Off,
}

impl Choice for ReduceMotion {
    const ALL: &'static [ReduceMotion] = &[ReduceMotion::Automatic, ReduceMotion::On, ReduceMotion::Off];

    fn label(self) -> &'static str {
        match self {
            ReduceMotion::Automatic => tr_mark!("prefs.automatic_fewer_frames_without"),
            ReduceMotion::On => tr_mark!("common.on"),
            ReduceMotion::Off => tr_mark!("common.off"),
        }
    }
}

/// How the interface is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum InterfaceLook {
    /// Plain surfaces, like Windows 11.
    #[default]
    Flat,
    /// Metal bars, glass buttons and panes in front of a background of real depth, like Mac OS X Leopard.
    Aqua,
    /// Everything square and white in a window with a colored frame, like the desktop of Windows 8.
    Windows8,
    /// Gray plates in hard light, pinstripes and scroll bars with arrows, like Mac OS 8.
    MacOs8,
    /// Flat gray panes and solid blocks below a title bar in the accent color, like the apps of Windows 10.
    Windows10,
    /// Panels and capsules of glass floating on one ground, with the window's buttons as colored lights, like
    /// macOS 26 Tahoe.
    Tahoe,
}

impl Choice for InterfaceLook {
    const ALL: &'static [InterfaceLook] = &[
        InterfaceLook::Flat,
        InterfaceLook::MacOs8,
        InterfaceLook::Aqua,
        InterfaceLook::Tahoe,
        InterfaceLook::Windows8,
        InterfaceLook::Windows10,
    ];

    fn label(self) -> &'static str {
        match self {
            InterfaceLook::Flat => tr_mark!("prefs.look_flat"),
            InterfaceLook::Aqua => tr_mark!("prefs.look_aqua"),
            InterfaceLook::MacOs8 => tr_mark!("prefs.look_macos8"),
            InterfaceLook::Windows8 => tr_mark!("prefs.look_windows8"),
            InterfaceLook::Windows10 => tr_mark!("prefs.look_windows10"),
            InterfaceLook::Tahoe => tr_mark!("prefs.look_tahoe"),
        }
    }
}

/// How the address bar shows the folder; a click on it turns it into a text field in both styles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AddressBar {
    /// One button per folder of the path, each with a menu of its subfolders.
    #[default]
    Breadcrumbs,
    /// The path as text, like a classic address bar.
    Path,
}

impl Choice for AddressBar {
    const ALL: &'static [AddressBar] = &[AddressBar::Breadcrumbs, AddressBar::Path];

    fn label(self) -> &'static str {
        match self {
            AddressBar::Breadcrumbs => tr_mark!("prefs.breadcrumbs_folder_menus"),
            AddressBar::Path => tr_mark!("prefs.path_as_text"),
        }
    }
}

/// How the item menu of the file list and the navigation pane is laid out; both hold the same commands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ContextMenuStyle {
    /// Every command is a line of text with its shortcut.
    Classic,
    /// Cut, copy, paste, rename and delete are a row of icon buttons, commands that belong together share a row of
    /// buttons, and the folder colors are a row of dots.
    #[default]
    Modern,
}

impl Choice for ContextMenuStyle {
    const ALL: &'static [ContextMenuStyle] = &[ContextMenuStyle::Modern, ContextMenuStyle::Classic];

    fn label(self) -> &'static str {
        match self {
            ContextMenuStyle::Classic => tr_mark!("prefs.context_menu_classic"),
            ContextMenuStyle::Modern => tr_mark!("prefs.context_menu_modern"),
        }
    }
}

/// Where a new tab opens (Ctrl+T, the "+" button, "Open in new tab", middle click). Pinned tabs stay in front;
/// a reopened closed tab returns to where it was, a duplicate stands right of its original.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum NewTabPosition {
    /// Right of the current tab (in its group when the new tab belongs to it).
    NextToCurrent,
    /// At the left end, right of the pinned tabs.
    Left,
    /// At the right end.
    #[default]
    Right,
}

impl Choice for NewTabPosition {
    const ALL: &'static [NewTabPosition] =
        &[NewTabPosition::NextToCurrent, NewTabPosition::Left, NewTabPosition::Right];

    fn label(self) -> &'static str {
        match self {
            NewTabPosition::NextToCurrent => tr_mark!("prefs.next_current_tab"),
            NewTabPosition::Left => tr_mark!("prefs.at_left_end"),
            NewTabPosition::Right => tr_mark!("prefs.at_right_end"),
        }
    }
}

/// Where a tab's terminals stand next to its file list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TerminalPlacement {
    #[default]
    Below,
    Beside,
}

impl Choice for TerminalPlacement {
    const ALL: &'static [TerminalPlacement] = &[TerminalPlacement::Below, TerminalPlacement::Beside];

    fn label(self) -> &'static str {
        match self {
            TerminalPlacement::Below => tr_mark!("common.below_list"),
            TerminalPlacement::Beside => tr_mark!("common.right_list"),
        }
    }
}

impl TerminalPlacement {
    /// The other placement.
    pub fn other(self) -> TerminalPlacement {
        match self {
            TerminalPlacement::Below => TerminalPlacement::Beside,
            TerminalPlacement::Beside => TerminalPlacement::Below,
        }
    }
}

/// Where a search shows its results.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ResultsIn {
    #[default]
    CurrentTab,
    NewTab,
}

impl Choice for ResultsIn {
    const ALL: &'static [ResultsIn] = &[ResultsIn::CurrentTab, ResultsIn::NewTab];

    fn label(self) -> &'static str {
        match self {
            ResultsIn::CurrentTab => tr_mark!("prefs.current_tab"),
            ResultsIn::NewTab => tr_mark!("common.new_tab"),
        }
    }
}

/// [`ResultsIn`] in its stored form, a bool that is true for [`ResultsIn::NewTab`].
pub(crate) mod new_tab_flag {
    use super::ResultsIn;
    use serde::{Deserialize, Deserializer, Serializer};

    pub(crate) fn serialize<S: Serializer>(place: &ResultsIn, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_bool(*place == ResultsIn::NewTab)
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<ResultsIn, D::Error> {
        Ok(if bool::deserialize(d)? { ResultsIn::NewTab } else { ResultsIn::CurrentTab })
    }
}

/// [`TerminalPlacement`] in its stored form, a bool that is true for [`TerminalPlacement::Below`].
pub(crate) mod below_flag {
    use super::TerminalPlacement;
    use serde::{Deserialize, Deserializer, Serializer};

    pub(crate) fn serialize<S: Serializer>(placement: &TerminalPlacement, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_bool(*placement == TerminalPlacement::Below)
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<TerminalPlacement, D::Error> {
        Ok(if bool::deserialize(d)? { TerminalPlacement::Below } else { TerminalPlacement::Beside })
    }
}

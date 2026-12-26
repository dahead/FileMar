//! The states of a list's views: the classic views' state, always there, and the other views' states by registry
//! position (`filemar_view::registry::ViewSlots`), made on first use.

use filemar_core::settings::ClassicMode;
use filemar_core::settings::ViewId;
use filemar_i18n::tr_mark;
use filemar_ui_base::pen::Pen;
use filemar_view::registry::{FolderChange, ModeIcon, ModeSpec, ViewRegistry, ViewSlots, ViewSpec, empty_of, make_of};
use filemar_view::view_cx::ViewMut;
use filemar_view::view_roles::ListView;
use filemar_view::view_submenu::SubmenuPart;
use gpui::App;

/// The state of the details, list, tiles and icon views: always there, as they are the usual views.
#[derive(Default)]
pub(super) struct ClassicState {
    /// The details view's column header.
    pub(crate) header: filemar_view::rows::Header,
}

/// The classic views; the list paints them itself and keeps their state ([`ViewStates::classic`]) until they are a
/// view of their own.
pub(crate) const CLASSIC: ViewSpec = ViewSpec {
    id: ViewId::CLASSIC,
    modes: &[
        classic(ClassicMode::Details),
        classic(ClassicMode::List),
        classic(ClassicMode::Tiles),
        classic(ClassicMode::MediumIcons),
        classic(ClassicMode::LargeIcons),
    ],
    commands: &[],
    make: make_of::<ClassicState>,
    empty: empty_of::<ClassicState>,
    folder_look: false,
    stays_on_browse: false,
    folder_change: FolderChange::TurnsPage,
    marks_type_ahead: false,
    filter_marks: &[],
    deep: filemar_view::registry::DeepUse::Keeps,
    groups: filemar_view::registry::GroupUse::Shows,
    settings: None,
    forget_widths: None,
};

const fn classic(mode: ClassicMode) -> ModeSpec {
    let label = match mode {
        ClassicMode::Details => tr_mark!("cmd.details"),
        ClassicMode::List => tr_mark!("cmd.list"),
        ClassicMode::Tiles => tr_mark!("cmd.tiles"),
        ClassicMode::MediumIcons => tr_mark!("cmd.medium_icons"),
        ClassicMode::LargeIcons => tr_mark!("cmd.large_icons"),
    };
    let icon = match mode {
        ClassicMode::Details => ModeIcon(details_icon),
        ClassicMode::List => ModeIcon(list_icon),
        ClassicMode::Tiles => ModeIcon(tiles_icon),
        ClassicMode::MediumIcons => ModeIcon(medium_icons_icon),
        ClassicMode::LargeIcons => ModeIcon(large_icons_icon),
    };
    ModeSpec { mode: mode.id(), label, icon, submenu: None, part: SubmenuPart::First }
}

/// Three rows, each an icon and two columns of text.
fn details_icon(p: &mut Pen<'_>) {
    for y in [-5.0, 0.0, 5.0] {
        p.fill_rect(-6.0, y, 2.4, 2.4);
        p.line((-3.0, y), (1.5, y));
        p.line((3.5, y), (7.0, y));
    }
}

/// Two columns of short rows, each an icon and its name.
fn list_icon(p: &mut Pen<'_>) {
    for x in [-7.0, 1.0] {
        for y in [-5.0, 0.0, 5.0] {
            p.fill_rect(x + 1.2, y, 2.4, 2.4);
            p.line((x + 3.5, y), (x + 6.5, y));
        }
    }
}

/// Two tiles, each an icon with two lines of text beside it.
fn tiles_icon(p: &mut Pen<'_>) {
    for y in [-4.0, 4.0] {
        p.rect(-4.5, y, 5.0, 5.0);
        p.line((0.5, y - 1.5), (7.0, y - 1.5));
        p.line((0.5, y + 1.5), (5.0, y + 1.5));
    }
}

/// Nine small icons.
fn medium_icons_icon(p: &mut Pen<'_>) {
    for x in [-5.0, 0.0, 5.0] {
        for y in [-5.0, 0.0, 5.0] {
            p.rect(x, y, 3.0, 3.0);
        }
    }
}

/// Four large icons.
fn large_icons_icon(p: &mut Pen<'_>) {
    for x in [-3.75, 3.75] {
        for y in [-3.75, 3.75] {
            p.rect(x, y, 5.5, 5.5);
        }
    }
}

pub(super) struct ViewStates {
    /// The classic views' state.
    pub(crate) classic: ClassicState,
    /// The registry position of the classic views (their slot stays empty).
    classic_ix: usize,
    /// The other views' states.
    slots: ViewSlots,
}

impl ViewStates {
    pub(super) fn new(registry: &'static ViewRegistry) -> Self {
        let classic_ix = registry.index_of_id(CLASSIC.id).expect("the classic views are registered");
        Self { classic: ClassicState::default(), classic_ix, slots: ViewSlots::new(registry) }
    }

    /// Whether `ix` is the classic views' position.
    pub(super) fn is_classic(&self, ix: usize) -> bool {
        ix == self.classic_ix
    }

    /// The state of view `ix`, made if it was not (it hears of the settings then).
    pub(super) fn view_mut(&mut self, ix: usize, vcx: &mut ViewMut<'_>, cx: &mut App) -> &mut dyn ListView {
        if self.is_classic(ix) { &mut self.classic } else { self.slots.view_mut(ix, vcx, cx) }
    }

    /// The state of view `ix` if it was made (the classic views' always is).
    pub(super) fn view_made(&mut self, ix: usize) -> Option<&mut dyn ListView> {
        if self.is_classic(ix) { Some(&mut self.classic) } else { self.slots.view_made(ix) }
    }

    /// The state of view `ix` for reading (one not made reads as empty).
    pub(super) fn view(&self, ix: usize) -> &dyn ListView {
        if self.is_classic(ix) { &self.classic } else { self.slots.view(ix) }
    }

    /// View `old` was left for `new`: `old` is left at the next paint, `new` (entered again before it) is not.
    pub(super) fn mark_left(&mut self, old: usize, new: usize) {
        self.slots.mark_left(old, new);
    }

    /// The views left since the last paint; forgotten here.
    pub(super) fn take_left(&mut self) -> impl Iterator<Item = usize> + use<> {
        self.slots.take_left()
    }
}

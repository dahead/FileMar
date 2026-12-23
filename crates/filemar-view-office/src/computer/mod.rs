//! The computer on the desk ([`Computer`]). Switched on, its screen shows a [`desktop`] with all [`projects`], the [`files`]
//! of the current one, what filemar [suggests](suggestions), and the pictures in the [`frames`] on the desk; else a [screen saver](saver) until the mouse moves over the monitor. When the timer
//! has waited for long, it shows a [`question`]. Its pages have a dark [`look`] while the room is dark, and more room while
//! the screen fills the picture ([`Extent`]). What the user asks for on the screen and what is not up to the computer
//! reaches the view as a [`Wish`].

mod desktop;
mod files;
mod frames;
mod look;
mod projects;
mod question;
mod saver;
mod suggestions;

use crate::model::{Frame, ProjectId};
use crate::room::Brightness;
use desktop::Desktop;
use filemar_fs::path::{ItemPath, Place};
use filemar_ui_base::anim::Motion;
use filemar_ui_base::color::hex;
use filemar_ui_base::geom::{V2, v2};
use filemar_view::view_host::ViewHost;
use gpui::space::Sheet;
use gpui::{
    AnyElement, App, AppContext as _, Entity, IntoElement as _, ParentElement as _, Rgba, Styled as _, Window, div, px,
    size,
};
use look::Look;
use std::time::Duration;

/// The size the screen is laid out in while it is one thing of the room among others, in pixels.
const SIZE: V2 = v2(800.0, 457.0);

/// How much of the picture the screen takes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Extent {
    /// It is seen with the room around it.
    #[default]
    InRoom,
    /// It fills a picture of this size.
    Full(V2),
}

impl Extent {
    /// The size the screen is laid out in. One that fills the picture has as many pixels as are seen of it, so that it
    /// is sharp and shows more, but never fewer than usual.
    fn size(self) -> V2 {
        match self {
            Extent::InRoom => SIZE,
            Extent::Full(picture) => SIZE * (picture.x / SIZE.x).min(picture.y / SIZE.y).max(1.0),
        }
    }
}

const DARK: Rgba = hex(0x14171C);
const PALE: Rgba = hex(0x8A93A0);
const LIGHT: Rgba = hex(0xE8EBEF);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Power {
    On,
    Off,
}

/// What the user comes to the computer for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Visit {
    /// Nothing special: it shows what it showed last, at first the files of the current project.
    Look,
    /// The files of the current project.
    Files,
    /// One of them.
    File(ItemPath),
    /// An item where it lies on the disk.
    Place(ItemPath),
    /// The picture frames.
    Frames,
    /// A picture for this frame, to be chosen among the files.
    Picture(Frame),
}

/// What the user wants that the view has to do.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Wish {
    /// They clicked the screen from afar.
    Approach,
    /// One step back: from the full screen to the monitor, from there to the overview.
    Leave,
    /// The screen shall fill the picture, or no longer.
    SwitchExtent,
    SwitchOff,
    /// Nobody has used it for a while: the screen saver.
    Sleep,
    /// Open these files with their programs.
    OpenFiles(Vec<ItemPath>),
    /// Show this folder in filemar itself.
    OpenPlace(Place),
}

/// What the computer does.
#[derive(Default)]
enum Activity {
    /// The screen saver runs until the pointer moves over the monitor.
    #[default]
    Asleep,
    /// The user switched it off with the pointer maybe still on the monitor: only once that has left it does the screen
    /// saver run.
    SwitchedOff,
    /// The pointer moved over the monitor: the next frame shows the desktop.
    Waking,
    Used(Entity<Desktop>),
}

/// Whether what is on the screen can be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScreenUse {
    Open,
    /// The user places things: the screen saver runs even if the computer is on.
    Blocked,
}

#[derive(Default)]
pub(crate) struct Computer {
    /// Made with the first frame, and anew for another size.
    screen: Option<Sheet>,
    activity: Activity,
}

impl Computer {
    pub(crate) fn power(&self) -> Power {
        if self.desktop().is_some() { Power::On } else { Power::Off }
    }

    fn desktop(&self) -> Option<&Entity<Desktop>> {
        match &self.activity {
            Activity::Used(desktop) => Some(desktop),
            Activity::Asleep | Activity::SwitchedOff | Activity::Waking => None,
        }
    }

    /// The desktop, switched on if it is off.
    fn switched_on(&mut self, host: &'static dyn ViewHost, window: &mut Window, cx: &mut App) -> Entity<Desktop> {
        if let Some(desktop) = self.desktop() {
            return desktop.clone();
        }
        let desktop = cx.new(|cx| Desktop::new(host, window, cx));
        self.activity = Activity::Used(desktop.clone());
        desktop
    }

    /// The pointer moved, `over_monitor` or elsewhere.
    pub(crate) fn pointer_moved(&mut self, over_monitor: bool) {
        match (&self.activity, over_monitor) {
            (Activity::Asleep, true) => self.activity = Activity::Waking,
            (Activity::SwitchedOff, false) => self.activity = Activity::Asleep,
            (Activity::Asleep | Activity::SwitchedOff | Activity::Waking | Activity::Used(_), _) => {}
        }
    }

    /// Shows the desktop if the pointer woke it. The keys stay where they are.
    pub(crate) fn wake(&mut self, host: &'static dyn ViewHost, window: &mut Window, cx: &mut App) {
        match self.activity {
            Activity::Waking => self.show(Visit::Look, host, window, cx),
            Activity::Asleep | Activity::SwitchedOff | Activity::Used(_) => {}
        }
    }

    /// The sheet on its screen, which takes up `extent`.
    pub(crate) fn screen(&mut self, extent: Extent) -> Sheet {
        let wanted = extent.size();
        let wanted = size(px(wanted.x), px(wanted.y));
        match self.screen {
            Some(screen) if screen.size() == wanted => screen,
            Some(_) | None => *self.screen.insert(Sheet::new(wanted).expect("the screen has an area")),
        }
    }

    /// Shows what the user comes for, switched on if it is off, and takes the keys.
    pub(crate) fn visit(&mut self, visit: Visit, host: &'static dyn ViewHost, window: &mut Window, cx: &mut App) {
        let desktop = self.switched_on(host, window, cx);
        desktop.update(cx, |desktop, cx| desktop.visit(visit, window, cx));
    }

    /// Shows `visit`, switched on if it is off. The keys stay where they are.
    pub(crate) fn show(&mut self, visit: Visit, host: &'static dyn ViewHost, window: &mut Window, cx: &mut App) {
        let desktop = self.switched_on(host, window, cx);
        desktop.update(cx, |desktop, cx| desktop.show(visit, cx));
    }

    pub(crate) fn switch_off(&mut self) {
        self.activity = Activity::SwitchedOff;
    }

    pub(crate) fn sleep(&mut self) {
        self.activity = Activity::Asleep;
    }

    /// Whether the keys go to it.
    pub(crate) fn has_keys(&self, window: &Window, cx: &App) -> bool {
        self.desktop().is_some_and(|desktop| desktop.read(cx).has_keys(window, cx))
    }

    /// The current project, while its files are to be seen.
    pub(crate) fn shown_project(&self, cx: &App) -> Option<ProjectId> {
        self.desktop()?.read(cx).shown_project(cx)
    }

    /// What the user wants since the last call.
    pub(crate) fn take_wishes(&self, cx: &mut App) -> Vec<Wish> {
        match self.desktop() {
            // Asked with every frame: a look first, so that nothing counts as changed.
            Some(desktop) if desktop.read(cx).has_wishes() => desktop.update(cx, |desktop, _| desktop.take_wishes()),
            Some(_) | None => Vec::new(),
        }
    }

    /// The desktop, if it is to be seen in this `screen_use`.
    fn seen_desktop(&self, screen_use: ScreenUse) -> Option<&Entity<Desktop>> {
        match screen_use {
            ScreenUse::Open => self.desktop(),
            ScreenUse::Blocked => None,
        }
    }

    /// How long the screen stays as it is by itself; `None` until something happens.
    pub(crate) fn lasts(&self, screen_use: ScreenUse, motion: Motion) -> Option<Duration> {
        match self.seen_desktop(screen_use) {
            Some(_) => None,
            None => saver::lasts(motion),
        }
    }

    /// What the screen shows in a room of this `brightness`. While it is off it still tells that `suggestions` wait.
    pub(crate) fn element(
        &self,
        screen_use: ScreenUse,
        extent: Extent,
        suggestions: usize,
        brightness: Brightness,
        motion: Motion,
        cx: &mut App,
    ) -> AnyElement {
        let look = Look::in_room(brightness);
        let shown = match self.seen_desktop(screen_use) {
            Some(desktop) => {
                // Asked with every frame: a look first, so that nothing counts as changed.
                if desktop.read(cx).look() != look {
                    desktop.update(cx, |desktop, cx| desktop.set_look(look, cx));
                }
                if desktop.read(cx).extent() != extent {
                    desktop.update(cx, |desktop, cx| desktop.set_extent(extent, cx));
                }
                desktop.clone().into_any_element()
            }
            None => saver::element(suggestions, motion),
        };
        let question = match screen_use {
            ScreenUse::Open => question::element(look.colors(), cx),
            ScreenUse::Blocked => None,
        };
        div().size_full().relative().child(shown).children(question).into_any_element()
    }
}

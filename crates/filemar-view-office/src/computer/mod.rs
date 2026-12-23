//! The computer on the desk ([`Computer`]). Switched on, its screen shows a [`desktop`] with the projects' [`files`], and what
//! filemar [suggests](suggestions); else a screen saver that stands still, so that it costs no frames, until the mouse moves over the monitor. When the timer has waited for long, it
//! shows a [`question`]. Its pages have a dark [`look`] while the room is dark. What the user asks for
//! on the screen and what is not up to the computer reaches the view as a [`Wish`].

mod desktop;
mod files;
mod look;
mod question;
mod suggestions;

use crate::model::{ClockTime, ProjectId};
use crate::room::Brightness;
use desktop::Desktop;
use filemar_fs::path::{ItemPath, Place};
use filemar_i18n::tn;
use filemar_ui_base::color::hex;
use filemar_ui_base::geom::{V2, v2};
use filemar_view::view_host::ViewHost;
use gpui::space::Sheet;
use gpui::{
    AnyElement, App, AppContext as _, Entity, FontWeight, IntoElement as _, ParentElement as _, Rgba, Styled as _,
    Window, div, px, relative, size,
};
use look::Look;

/// The size the screen is laid out in, in pixels.
const SIZE: V2 = v2(800.0, 457.0);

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
    /// Nothing special: it shows what it showed last, or the files of a project.
    Look,
    /// The files of a project.
    Project(ProjectId),
    /// One of them.
    File(ProjectId, ItemPath),
    /// An item where it lies on the disk.
    Place(ItemPath),
}

/// What the user wants that the view has to do.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Wish {
    /// They clicked the screen from afar.
    Approach,
    Leave,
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

#[derive(Default)]
pub(crate) struct Computer {
    /// Made with the first frame.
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

    /// The sheet on its screen.
    pub(crate) fn screen(&mut self) -> Sheet {
        *self.screen.get_or_insert_with(|| Sheet::new(size(px(SIZE.x), px(SIZE.y))).expect("the screen has an area"))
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

    /// The project whose files it shows.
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

    /// What the screen shows while the user places things and nothing on it can be used.
    pub(crate) fn resting_element(&self, suggestions: usize) -> AnyElement {
        saver(suggestions)
    }

    /// What the screen shows in a room of this `brightness`. While it is off it still tells that `suggestions` wait.
    pub(crate) fn element(&self, suggestions: usize, brightness: Brightness, cx: &mut App) -> AnyElement {
        let look = Look::in_room(brightness);
        let shown = match self.desktop() {
            Some(desktop) => {
                // Asked with every frame: a look first, so that nothing counts as changed.
                if desktop.read(cx).look() != look {
                    desktop.update(cx, |desktop, cx| desktop.set_look(look, cx));
                }
                desktop.clone().into_any_element()
            }
            None => saver(suggestions),
        };
        div().size_full().relative().child(shown).children(question::element(look.colors(), cx)).into_any_element()
    }
}

/// The dark screen with the program's name, which has another place each time the light outside changes.
fn saver(suggestions: usize) -> AnyElement {
    /// How far the name goes from one time to the next, as parts of the way across and down.
    const STRIDE: V2 = v2(0.37, 0.23);
    const ACROSS: f32 = 0.7;
    const DOWN: f32 = 0.85;
    const MINUTES_PER_STEP: u16 = 5;
    let step = f32::from(ClockTime::shown_now().minutes() / MINUTES_PER_STEP);
    // There and back again.
    let along = |stride: f32| 1.0 - ((step * stride).rem_euclid(2.0) - 1.0).abs();
    let waiting = (suggestions > 0).then(|| {
        let text = tn!("office.pc_suggestions_wait", suggestions);
        div().text_size(px(17.0)).font_weight(FontWeight::NORMAL).text_color(PALE).child(text)
    });
    let name = div()
        .absolute()
        .left(relative(along(STRIDE.x) * ACROSS))
        .top(relative(along(STRIDE.y) * DOWN))
        .text_size(px(44.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(hex(0x5D7FA8))
        .child("filemar")
        .children(waiting);
    div().size_full().relative().bg(hex(0x07090C)).child(name).into_any_element()
}

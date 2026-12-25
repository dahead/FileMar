//! The settings window's single fields, made when their row is first shown: the rsync program, the date pattern, the
//! update sources, the two sliders of the View page with the values they edit, and those of the views ([`ViewSliders`]).

use crate::prefs::setting_id::ViewSetting;
use crate::widgets::TextInput;
use crate::widgets::bounded::Bounded;
use crate::widgets::slider::Slider;
use filemar_core::settings::{Parallax, ScrollLines, SeeThrough};
use filemar_i18n::{tf, tn};
use filemar_view::settings_rows::SetChoice;
use gpui::{Entity, Subscription};

/// A text field with its subscription.
pub(crate) type Field = (Entity<TextInput>, Subscription);

/// The icon size of the large icons view as its slider offers it: the view's zoom range (64–512 pixels) in steps of
/// 16.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LargeIconSize(pub(crate) u32);

impl Bounded for LargeIconSize {
    const MIN: i64 = 64;
    const MAX: i64 = 512;
    const STEP: i64 = 16;

    fn from_number(n: i64) -> Self {
        LargeIconSize(n as u32)
    }

    fn number(self) -> i64 {
        i64::from(self.0)
    }

    fn text(self) -> String {
        tn!("prefs.pixels", self.0)
    }
}

impl Bounded for ScrollLines {
    const MIN: i64 = ScrollLines::MIN as i64;
    const MAX: i64 = ScrollLines::MAX as i64;

    fn from_number(n: i64) -> Self {
        ScrollLines::new(n as u32)
    }

    fn number(self) -> i64 {
        i64::from(self.get())
    }

    fn text(self) -> String {
        tn!("prefs.rows", self.get())
    }
}

impl Bounded for Parallax {
    const MIN: i64 = 0;
    const MAX: i64 = Parallax::MAX as i64;
    const STEP: i64 = Parallax::STEP as i64;

    fn from_number(n: i64) -> Self {
        Parallax::new(n as u32)
    }

    fn number(self) -> i64 {
        i64::from(self.percent())
    }

    fn text(self) -> String {
        tf!("prefs.percent", self.percent())
    }
}

impl Bounded for SeeThrough {
    const MIN: i64 = 0;
    const MAX: i64 = SeeThrough::MAX as i64;
    const STEP: i64 = SeeThrough::STEP as i64;

    fn from_number(n: i64) -> Self {
        SeeThrough::new(n as u32)
    }

    fn number(self) -> i64 {
        i64::from(self.percent())
    }

    fn text(self) -> String {
        tf!("prefs.percent", self.percent())
    }
}

/// The sliders of the Aqua look on the Appearance page; they save when released.
pub(crate) struct LookSliders {
    pub(crate) parallax: Entity<Slider<Parallax>>,
    pub(crate) see_through: Entity<Slider<SeeThrough>>,
    _subs: [Subscription; 2],
}

impl LookSliders {
    pub(crate) fn new(
        parallax: Entity<Slider<Parallax>>,
        see_through: Entity<Slider<SeeThrough>>,
        subs: [Subscription; 2],
    ) -> Self {
        LookSliders { parallax, see_through, _subs: subs }
    }
}

/// The two sliders of the View page; they save when released (not on every step of a drag).
pub(crate) struct Sliders {
    large_icons: Entity<Slider<LargeIconSize>>,
    scroll_lines: Entity<Slider<ScrollLines>>,
    _subs: [Subscription; 2],
}

impl Sliders {
    pub(crate) fn new(
        large_icons: Entity<Slider<LargeIconSize>>,
        scroll_lines: Entity<Slider<ScrollLines>>,
        subs: [Subscription; 2],
    ) -> Self {
        Sliders { large_icons, scroll_lines, _subs: subs }
    }

    /// The size of large icons.
    pub(crate) fn large_icons(&self) -> &Entity<Slider<LargeIconSize>> {
        &self.large_icons
    }

    /// The rows per mouse wheel step.
    pub(crate) fn scroll_lines(&self) -> &Entity<Slider<ScrollLines>> {
        &self.scroll_lines
    }
}

/// A slider of a view, whose values are what choosing them stores.
pub(crate) type ViewSlider = Slider<SetChoice>;

/// The sliders among the views' rows, by their row; they save when released.
#[derive(Default)]
pub(crate) struct ViewSliders(Vec<(ViewSetting, Entity<ViewSlider>, Subscription)>);

impl ViewSliders {
    pub(crate) fn find(&self, setting: ViewSetting) -> Option<&Entity<ViewSlider>> {
        self.0.iter().find(|(of, ..)| *of == setting).map(|(_, slider, _)| slider)
    }

    pub(crate) fn add(&mut self, setting: ViewSetting, slider: Entity<ViewSlider>, stores: Subscription) {
        self.0.push((setting, slider, stores));
    }
}

/// The fields made when first shown (`None` until then, and again after an import replaced the settings).
#[derive(Default)]
pub(crate) struct Fields {
    pub(crate) rsync_program: Option<Field>,
    pub(crate) date_pattern: Option<Field>,
    pub(crate) update_url: Option<Field>,
    pub(crate) sliders: Option<Sliders>,
    pub(crate) look_sliders: Option<LookSliders>,
    pub(crate) view_sliders: ViewSliders,
}

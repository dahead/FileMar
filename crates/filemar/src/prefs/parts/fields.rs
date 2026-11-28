//! The settings window's single fields, made when their row is first shown: the rsync program, the date pattern, the
//! update sources and the two sliders of the View page.

use crate::widgets::TextInput;
use crate::widgets::slider::Slider;
use gpui::{Entity, Subscription};

/// A text field with its subscription.
pub(crate) type Field = (Entity<TextInput>, Subscription);

/// The two sliders of the View page; they save when released (not on every step of a drag).
pub(crate) struct Sliders {
    large_icons: Entity<Slider>,
    scroll_lines: Entity<Slider>,
    _subs: [Subscription; 2],
}

impl Sliders {
    pub(crate) fn new(large_icons: Entity<Slider>, scroll_lines: Entity<Slider>, subs: [Subscription; 2]) -> Self {
        Sliders { large_icons, scroll_lines, _subs: subs }
    }

    /// The size of large icons.
    pub(crate) fn large_icons(&self) -> &Entity<Slider> {
        &self.large_icons
    }

    /// The rows per mouse wheel step.
    pub(crate) fn scroll_lines(&self) -> &Entity<Slider> {
        &self.scroll_lines
    }
}

/// The fields made when first shown (`None` until then, and again after an import replaced the settings).
#[derive(Default)]
pub(crate) struct Fields {
    pub(crate) rsync_program: Option<Field>,
    pub(crate) date_pattern: Option<Field>,
    pub(crate) update_url: Option<Field>,
    pub(crate) sliders: Option<Sliders>,
}

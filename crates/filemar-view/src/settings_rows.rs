//! A view's rows on the settings pages: the view describes them through [`SettingsRows`] (sections, help, switches,
//! drop-downs over its own section of the settings), the app draws them with its settings widgets. So the settings
//! dialog names no view; a view that has settings gives a [`SettingsSpec`] in its registration.

use filemar_core::view_sections::ViewSections;

/// Stores a switch's new value into the views' sections of the settings.
pub type SetToggle = Box<dyn Fn(&mut ViewSections, bool)>;
/// Stores the option chosen in a drop-down (its index) into the views' sections of the settings.
pub type SetChoice = Box<dyn Fn(&mut ViewSections, usize)>;

/// What a view can put on a settings page, drawn by the app.
pub trait SettingsRows {
    /// A section's heading (a message id's text).
    fn section(&mut self, title: &'static str);
    /// A line of help below the heading.
    fn help(&mut self, text: &str);
    /// A switch.
    fn toggle(&mut self, label: &str, help: &str, value: bool, set: SetToggle);
    /// A drop-down of `options`, `current` the shown one's index (`None`: none of them).
    fn choice(&mut self, label: &str, help: &str, current: Option<usize>, options: &[&str], set: SetChoice);
}

/// A drop-down of `options` (value and label) showing `value`; `set` stores the chosen value.
pub fn choice_of<T: Copy + PartialEq + 'static>(
    rows: &mut dyn SettingsRows,
    label: &str,
    help: &str,
    value: T,
    options: &[(T, &str)],
    set: impl Fn(&mut ViewSections, T) + 'static,
) {
    let current = options.iter().position(|(v, _)| *v == value);
    let labels: Vec<&str> = options.iter().map(|(_, l)| *l).collect();
    let values: Vec<T> = options.iter().map(|(v, _)| *v).collect();
    rows.choice(label, help, current, &labels, Box::new(move |s, ix| set(s, values[ix])));
}

/// The rows a view adds to the settings pages, from the settings' view sections.
pub struct SettingsSpec {
    /// Its section of the Special views page.
    pub page: fn(&mut dyn SettingsRows, &ViewSections),
    /// Its keys on the Keyboard shortcuts page.
    pub keys: Option<fn(&mut dyn SettingsRows, &ViewSections)>,
}

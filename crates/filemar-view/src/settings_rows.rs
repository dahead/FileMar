//! A view's rows on the settings pages: the view describes them through [`SettingsRows`] (sections, help, switches,
//! drop-downs and sliders over its own section of the settings), the app draws them with its settings widgets. So the settings
//! dialog names no view; a view that has settings gives a [`SettingsSpec`] in its registration. A drop-down's
//! or slider's options each carry what choosing them stores, so values are chosen by value, never by their position.

use filemar_core::view_sections::ViewSections;
use filemar_fs::path::{LocalPath, PathCase};
use filemar_i18n::{Choice, t};
use gpui::SharedString;
use std::rc::Rc;

/// Stores a switch's new value into the views' sections of the settings.
pub type SetToggle = Box<dyn Fn(&mut ViewSections, bool)>;
/// Stores one option of a drop-down or slider into the views' sections of the settings.
pub type SetChoice = Rc<dyn Fn(&mut ViewSections)>;

/// Stores a folder the user chose into the views' sections of the settings.
pub type AddFolder = Rc<dyn Fn(&mut ViewSections, LocalPath)>;

/// A folder in a list of them.
pub struct ListedFolder {
    pub path: LocalPath,
    /// What removing it from the list stores.
    pub remove: SetChoice,
}

/// The user's folders and how paths compare, for settings about folders.
#[derive(Clone, Debug)]
pub struct FolderFacts {
    /// `None` while it is not known yet.
    pub home: Option<LocalPath>,
    pub case: PathCase,
}

/// One option of a drop-down or slider.
pub struct ChoiceOption {
    pub label: SharedString,
    /// The option is the value the setting has.
    pub chosen: bool,
    /// What choosing it stores.
    pub choose: SetChoice,
}

/// What a view can put on a settings page, drawn by the app.
pub trait SettingsRows {
    /// A section's heading (a message id's text).
    fn section(&mut self, title: &'static str);
    /// A line of help below the heading.
    fn help(&mut self, text: &str);
    /// A switch.
    fn toggle(&mut self, label: &str, help: &str, value: bool, set: SetToggle);
    /// A drop-down of `options` (none of them chosen: the button shows no value).
    fn choice(&mut self, label: &str, help: &str, options: Vec<ChoiceOption>) {
        self.choices(label, help, vec![options]);
    }
    /// Several drop-downs side by side that belong together, each with its options.
    fn choices(&mut self, label: &str, help: &str, drop_downs: Vec<Vec<ChoiceOption>>);
    /// A slider over `options` in their order; it stores when it is let go.
    fn slider(&mut self, label: &str, help: &str, options: Vec<ChoiceOption>);
    /// A list of folders, each of which can be removed, and a button to add one.
    fn folders(&mut self, label: &str, help: &str, folders: Vec<ListedFolder>, add: AddFolder);
    fn folder_facts(&self) -> FolderFacts;
}

/// A drop-down of every value of `T` showing `value`; `set` stores the chosen value.
pub fn choice_of<T: Choice>(
    rows: &mut dyn SettingsRows,
    label: &str,
    help: &str,
    value: T,
    set: impl Fn(&mut ViewSections, T) + 'static,
) {
    let options: Vec<(T, &str)> = T::ALL.iter().map(|&v| (v, t(v.label()))).collect();
    choice_among(rows, label, help, value, &options, set);
}

/// A drop-down of `options` (value and label) showing `value`; `set` stores the chosen value.
pub fn choice_among<T: Copy + PartialEq + 'static>(
    rows: &mut dyn SettingsRows,
    label: &str,
    help: &str,
    value: T,
    options: &[(T, &str)],
    set: impl Fn(&mut ViewSections, T) + 'static,
) {
    let options = options.iter().map(|&(v, text)| (v, SharedString::from(text.to_owned())));
    rows.choice(label, help, options_of(value, options, set));
}

/// The options of a drop-down or slider for `options` (value and label) showing `value`; `set` stores the chosen value.
pub fn options_of<T: Copy + PartialEq + 'static>(
    value: T,
    options: impl IntoIterator<Item = (T, SharedString)>,
    set: impl Fn(&mut ViewSections, T) + 'static,
) -> Vec<ChoiceOption> {
    let set = Rc::new(set);
    options
        .into_iter()
        .map(|(v, label)| {
            let set = set.clone();
            ChoiceOption { label, chosen: v == value, choose: Rc::new(move |s| set(s, v)) }
        })
        .collect()
}

/// The rows a view adds to the settings pages, from the settings' view sections.
pub struct SettingsSpec {
    /// Its section of the Special views page.
    pub page: fn(&mut dyn SettingsRows, &ViewSections),
    /// Its keys on the Keyboard shortcuts page.
    pub keys: Option<fn(&mut dyn SettingsRows, &ViewSections)>,
}

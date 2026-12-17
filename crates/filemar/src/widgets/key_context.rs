//! The key contexts of the app: the names GPUI keeps on the focus path, by which a key handler learns what has the
//! keyboard. Each is set by the element it names and asked for with [`KeyContext::is_active`]; the text form exists
//! only at GPUI's interface.

use gpui::Window;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeyContext {
    /// A window's content.
    Window,
    FileList,
    Sidebar,
    JobsView,
    Terminal,
    Menu,
    /// A text field: plain keys are text there, not commands.
    TextInput,
    /// A modal dialog: Tab stays inside it.
    Dialog,
    /// A focused push button: Enter clicks it instead of the dialog's default button.
    Button,
    /// A focused check box or radio button: Space toggles it, Enter is the dialog's default button.
    Toggle,
}

impl KeyContext {
    /// The name GPUI knows the context by.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            KeyContext::Window => "Window",
            KeyContext::FileList => "FileList",
            KeyContext::Sidebar => "Sidebar",
            KeyContext::JobsView => "JobsView",
            KeyContext::Terminal => "Terminal",
            KeyContext::Menu => "Menu",
            KeyContext::TextInput => super::text_input::KEY_CONTEXT,
            KeyContext::Dialog => "Dialog",
            KeyContext::Button => "Button",
            KeyContext::Toggle => "Toggle",
        }
    }

    /// The context is on the focus path: what it names has the keyboard, or something inside it.
    pub(crate) fn is_active(self, window: &Window) -> bool {
        window.context_stack().iter().any(|c| c.contains(self.as_str()))
    }
}

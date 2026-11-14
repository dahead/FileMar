//! A file's own tab (a plugin's viewer provider): opened when the path of a file that a plugin shows is
//! entered in the address bar. A plugin's node with contents has such a tab too ([`node`]): a plugin that shows
//! its type fills it, else filemar's own text viewer does from what the node holds. The plugin reads and writes the file on its thread; filemar asks it on a worker of
//! this tab (never on the UI thread) and hosts what it hands over: a text in the editor ([`TextArea`], read-only
//! until the user switches on "Allow editing", then Ctrl+S saves through the plugin) or a read-only document
//! ([`DocView`], e.g. rendered Markdown). The bar and the body are drawn in [`view`].

mod node;
mod view;

use crate::preview::DocView;
use crate::widgets::text_area::{AreaEvent, TextArea};
use filemar_core::i18n::t;
use filemar_plugin_host::client::{Answer as PluginAnswer, Text};
use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, Global, SharedString, Subscription,
    Window,
};
use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;

/// What the tab tells its window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewEvent {
    /// The title (unsaved changes) or what the tab can do changed: the window redraws its bars.
    Changed,
    /// Saved as asked before closing the tab: the window closes it now.
    SavedForClose,
    /// "Show in folder": the file's folder opens in a new tab with the file selected.
    ShowInFolder,
}

enum Body {
    Loading,
    /// No running plugin shows this file (it is off, or not started yet): read once one registers.
    NoPlugin,
    Failed(SharedString),
    Text(Entity<TextArea>),
    Doc(DocView),
}

/// What the worker found out.
enum Answer {
    NoPlugin,
    Nothing,
    Plugin(PluginAnswer),
}

pub struct FileView {
    path: PathBuf,
    body: Body,
    /// The plugin's caption (encoding, "read-only").
    caption: String,
    /// The plugin lets the user edit the text.
    editable: bool,
    /// The user switched on editing.
    editing: bool,
    /// The editor's version at the last load or save.
    saved_version: u64,
    /// The text has changes that are not saved; shared with the tab, so closing it can ask without the entity.
    unsaved: Rc<Cell<bool>>,
    /// A load or save is running.
    busy: bool,
    /// The outcome of the last save or reload as the bar shows it (`true`: an error).
    note: Option<(SharedString, bool)>,
    focus: FocusHandle,
    /// Gone with the tab: a worker that waits for a plugin's answer gives up.
    alive: std::sync::Arc<()>,
    /// Pictures of a document no longer shown: freed from the window's texture atlas at the next draw.
    retired: Vec<std::sync::Arc<gpui::RenderImage>>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<ViewEvent> for FileView {}

impl Focusable for FileView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.body {
            Body::Text(editor) => editor.focus_handle(cx),
            _ => self.focus.clone(),
        }
    }
}

impl FileView {
    /// A tab for `path`; its content is asked for at once.
    pub fn new(path: PathBuf, cx: &mut Context<Self>) -> Self {
        let mut view = FileView {
            path,
            body: Body::Loading,
            caption: String::new(),
            editable: false,
            editing: false,
            saved_version: 0,
            unsaved: Rc::default(),
            busy: false,
            note: None,
            focus: cx.focus_handle(),
            alive: std::sync::Arc::default(),
            retired: Vec::new(),
            _subscriptions: Vec::new(),
        };
        view.load(false, cx);
        view
    }

    /// The text shown and whether the user may edit it (self-test).
    pub fn bench_text(&self, cx: &App) -> Option<(String, bool)> {
        match &self.body {
            Body::Text(editor) => Some((editor.read(cx).text().to_owned(), self.editable)),
            _ => None,
        }
    }

    /// The flag the tab keeps: the text has unsaved changes.
    pub fn unsaved_flag(&self) -> Rc<Cell<bool>> {
        self.unsaved.clone()
    }

    /// The text can be switched to editing ("Allow editing").
    pub fn can_edit(&self) -> bool {
        self.editable && matches!(self.body, Body::Text(_))
    }

    pub fn editing(&self) -> bool {
        self.editing
    }

    /// "Don't save": the changes are dropped with the tab, which may close now.
    pub fn discard(&mut self) {
        self.unsaved.set(false);
    }

    /// Ctrl+S does something now.
    pub fn can_save(&self) -> bool {
        self.editing && self.unsaved.get() && !self.busy
    }

    /// "Allow editing" on or off; the editor keeps its changes either way.
    pub fn set_editing(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Body::Text(editor) = &self.body else { return };
        if !self.editable || self.editing == on {
            return;
        }
        self.editing = on;
        let editor = editor.clone();
        editor.update(cx, |e, cx| e.set_read_only(!on, cx));
        let focus = gpui::Focusable::focus_handle(editor.read(cx), cx);
        window.focus(&focus, cx);
        cx.emit(ViewEvent::Changed);
        cx.notify();
    }

    /// F5: reads the file again – not over unsaved changes.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        if self.unsaved.get() {
            self.note = Some((t("Save the changes first, or undo them.").into(), true));
            cx.notify();
            return;
        }
        self.load(true, cx);
    }

    /// Called when the window redraws (plugins registering providers redraw every window): a tab that found no
    /// plugin tries again once one shows its file type. Cheap otherwise.
    pub fn provider_came(&mut self, cx: &mut Context<Self>) {
        let ext = || crate::plugins::providers::ext_of(&self.path);
        if matches!(self.body, Body::NoPlugin) && !self.busy && crate::plugins::providers::has_viewer(&ext()) {
            self.load(false, cx);
        }
    }

    /// Asks the plugin on a worker; `refresh`: the user reloads the file.
    fn load(&mut self, refresh: bool, cx: &mut Context<Self>) {
        self.busy = true;
        let path = self.path.clone();
        let alive = std::sync::Arc::downgrade(&self.alive);
        let answer = ask(move || {
            let closed = || alive.strong_count() == 0;
            if node::is_node(&path) {
                return node::load(&path, refresh, &closed);
            }
            let ext = crate::plugins::providers::ext_of(&path);
            if !crate::plugins::providers::has_viewer(&ext) {
                return Answer::NoPlugin;
            }
            let about = crate::plugins::providers::About::file(&path, &ext, false);
            match crate::plugins::providers::viewer(&about, refresh, &closed) {
                Some(answer) => Answer::Plugin(answer),
                None => Answer::Nothing,
            }
        });
        cx.spawn(async move |this, cx| {
            let answer = answer.await.unwrap_or(Answer::Nothing);
            let _ = this.update(cx, |view, cx| view.loaded(answer, cx));
        })
        .detach();
    }

    fn loaded(&mut self, answer: Answer, cx: &mut Context<Self>) {
        self.busy = false;
        self.note = None;
        if let Body::Doc(old) = &self.body {
            self.retired.extend(old.pictures());
        }
        match answer {
            Answer::Plugin(PluginAnswer::Text(Text { text, editable, caption })) => {
                self.caption = caption;
                self.editable = editable;
                self.editing &= editable;
                let read_only = !self.editing;
                let editor = match &self.body {
                    Body::Text(editor) => {
                        editor.update(cx, |e, cx| e.set_text(text, cx));
                        editor.clone()
                    }
                    _ => {
                        let editor = cx.new(|cx| TextArea::new(text, cx));
                        self._subscriptions = vec![
                            cx.subscribe(&editor, |view, _, _: &AreaEvent, cx| view.text_changed(cx)),
                            // The caret's line and column in the bar.
                            cx.observe(&editor, |_, _, cx| cx.notify()),
                        ];
                        self.body = Body::Text(editor.clone());
                        editor
                    }
                };
                editor.update(cx, |e, cx| e.set_read_only(read_only, cx));
                self.saved_version = editor.read(cx).version();
            }
            Answer::Plugin(PluginAnswer::Document { lines, wrap, caption }) => {
                (self.caption, self.editable, self.editing) = (caption, false, false);
                self.body = Body::Doc(DocView::new(&lines, wrap));
            }
            Answer::Plugin(PluginAnswer::Error(reason)) => self.body = Body::Failed(reason.into()),
            Answer::NoPlugin => self.body = Body::NoPlugin,
            Answer::Plugin(_) | Answer::Nothing => {
                self.body = Body::Failed(t("The plugin that shows this file did not answer.").into())
            }
        }
        self.unsaved.set(false);
        cx.emit(ViewEvent::Changed);
        cx.notify();
    }

    fn text_changed(&mut self, cx: &mut Context<Self>) {
        let Body::Text(editor) = &self.body else { return };
        let unsaved = editor.read(cx).version() != self.saved_version;
        self.note = None;
        if self.unsaved.replace(unsaved) != unsaved {
            cx.emit(ViewEvent::Changed);
        }
    }

    /// Ctrl+S: the plugin writes the text; `then_close`: the tab closes once it is saved.
    pub fn save(&mut self, then_close: bool, cx: &mut Context<Self>) {
        let Body::Text(editor) = &self.body else { return };
        if self.busy || !self.unsaved.get() {
            return;
        }
        self.busy = true;
        let (text, version) = (editor.read(cx).text().to_owned(), editor.read(cx).version());
        let path = self.path.clone();
        let answer = ask(move || {
            if node::is_node(&path) {
                return node::save(&path, text);
            }
            let ext = crate::plugins::providers::ext_of(&path);
            match crate::plugins::providers::save(&crate::plugins::providers::About::file(&path, &ext, false), text) {
                Some(answer) => Answer::Plugin(answer),
                None => Answer::Nothing,
            }
        });
        cx.spawn(async move |this, cx| {
            let answer = answer.await.unwrap_or(Answer::Nothing);
            let _ = this.update(cx, |view, cx| view.saved(answer, version, then_close, cx));
        })
        .detach();
        cx.notify();
    }

    fn saved(&mut self, answer: Answer, version: u64, then_close: bool, cx: &mut Context<Self>) {
        self.busy = false;
        let error = match answer {
            Answer::Plugin(PluginAnswer::Done) => None,
            Answer::Plugin(PluginAnswer::Error(reason)) => Some(filemar_core::tf!("Not saved: {}", reason)),
            _ => Some(t("Not saved: the plugin that shows this file did not answer.").to_owned()),
        };
        match error {
            Some(text) => self.note = Some((text.into(), true)),
            None => {
                self.saved_version = version;
                self.note = Some((t("Saved").into(), false));
                // Typed while saving: still unsaved.
                if let Body::Text(editor) = &self.body {
                    self.unsaved.set(editor.read(cx).version() != version);
                }
                if then_close && !self.unsaved.get() {
                    cx.emit(ViewEvent::SavedForClose);
                }
            }
        }
        cx.emit(ViewEvent::Changed);
        cx.notify();
    }
}

/// Runs `work` on a worker thread; its result arrives through the returned channel.
fn ask(work: impl FnOnce() -> Answer + Send + 'static) -> futures::channel::oneshot::Receiver<Answer> {
    let (tx, rx) = futures::channel::oneshot::channel();
    let _ = std::thread::Builder::new().name("file tab".into()).spawn(move || {
        let _ = tx.send(work());
    });
    rx
}

/// Viewers whose tabs move to another window, kept until that window takes them.
#[derive(Default)]
struct Parked(Vec<(u64, Entity<FileView>)>);

impl Global for Parked {}

/// Keeps `view` while its tab moves to another window; returns the key to take it back with.
pub fn park(view: Entity<FileView>, cx: &mut App) -> u64 {
    let key = view.entity_id().as_u64();
    cx.default_global::<Parked>().0.push((key, view));
    key
}

/// Takes a parked viewer back (in the window that received its tab).
pub fn unpark(key: u64, cx: &mut App) -> Option<Entity<FileView>> {
    let i = cx.try_global::<Parked>()?.0.iter().position(|(k, _)| *k == key)?;
    Some(cx.global_mut::<Parked>().0.swap_remove(i).1)
}

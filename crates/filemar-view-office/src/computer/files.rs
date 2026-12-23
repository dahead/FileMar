//! The computer's window with files and folders ([`Files`]): those of the current project, wherever they lie, or all
//! that a folder of the disk holds. A project's files are opened, renamed, taken out of it, looked for again or deleted here,
//! and a folder's are clipped to a project. A picture for a frame on the desk is chosen here too. Each shows its thumbnail if it has one. All can be dragged out. A project only gathers what is there already: no new
//! files or folders are made here.

use super::look::{Colors, Look};
use super::{PALE, Visit, Wish};
use crate::badge::Badge;
use crate::clip::Clip;
use crate::current::{current, take_up};
use crate::disk::{disk, look_for_files};
use crate::editor::parts::{Choice, button_over};
use crate::keeper::keeper;
use crate::model::{Board, ChangeId, Course, Frame, Office, Presence, Project, ProjectId, Renaming};
use crate::thumbnails::{self, thumbnails};
use filemar_fs::listing::{Ext, ItemKind, natural_cmp};
use filemar_fs::path::{FileName, ItemKey, ItemPath, LocalPath, NameProblem, NameShape, Place, rename_selection};
use filemar_fs::tree::FileClass;
use filemar_i18n::{t, tf, tn, tr_mark};
use filemar_ui_base::color::{SIGNAL_RED, hex, hex_alpha};
use filemar_ui_base::pen::icon;
use filemar_view::view_host::{Icon, LocationKind, ViewHost};
use filemar_view::view_roles::DraggedItem;
use gpui::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Div, Entity, EventEmitter, FocusHandle, FontWeight,
    InteractiveElement as _, IntoElement, KeyDownEvent, ObjectFit, ParentElement as _, Render, ScrollStrategy,
    SharedString, StatefulInteractiveElement as _, Styled as _, StyledImage as _, Subscription,
    UniformListScrollHandle, Window, div, img, px, relative, uniform_list,
};
use gpui_text_input::{InputEvent, TextInput};
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;

const ROW_HEIGHT: f32 = 42.0;
/// The longer side of a thumbnail, and the size of a symbol in its place.
const THUMBNAIL: f32 = 36.0;
const SYMBOL: f32 = 32.0;

/// A file or folder in the list.
#[derive(Clone, Debug, PartialEq)]
struct Entry {
    path: ItemPath,
    name: SharedString,
    kind: ItemKind,
    presence: Presence,
}

impl Entry {
    fn new(path: ItemPath, kind: ItemKind, presence: Presence) -> Entry {
        let name = path.name().map_or_else(|| path.to_string(), |name| name.into_owned());
        Entry { path, name: name.into(), kind, presence }
    }

    /// Where it lies on this computer, if it can have a thumbnail.
    fn pictured(&self) -> Option<&LocalPath> {
        match self.presence {
            Presence::Present if !self.kind.is_folder() => self.path.local(),
            Presence::Present | Presence::Missing => None,
        }
    }

    /// Whether it is a picture on this computer, which a frame can take.
    fn is_picture(&self) -> bool {
        let ext = Ext::of_name(&self.name);
        self.pictured().is_some() && FileClass::of(ext.as_ref()) == FileClass::Image
    }

    fn dragged(&self) -> DraggedItem {
        DraggedItem { path: self.path.clone(), kind: self.kind }
    }
}

/// What a folder holds.
#[derive(Clone, Debug)]
enum Contents {
    Reading,
    Read(Rc<[Entry]>),
    /// It could not be read, for this reason.
    Failed(SharedString),
}

/// What the list shows.
#[derive(Clone, Debug)]
enum Shown {
    /// The files of the current project, whichever that is.
    Project,
    Folder(LocalPath, Contents),
}

/// A project's file whose name is being written.
struct NameField {
    item: ItemPath,
    input: Entity<TextInput>,
    problem: Option<NameProblem>,
    _written: Subscription,
}

/// What the user is in the middle of.
enum Errand {
    None,
    Rename(NameField),
    /// They are asked whether the selected files shall be deleted.
    Delete,
    /// They look for the place a project's missing file is at now.
    FindAgain(ProjectId, ItemPath),
    /// They choose the picture for this frame.
    Picture(Frame),
}

impl Errand {
    /// Whether it goes on while the user looks into other folders for it.
    fn goes_along(&self) -> bool {
        match self {
            Errand::FindAgain(..) | Errand::Picture(_) => true,
            Errand::None | Errand::Rename(_) | Errand::Delete => false,
        }
    }
}

/// What can be done with the selected entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Open,
    Rename,
    ShowInFolder,
    FindAgain,
    Unlink,
    Delete,
    Clip,
}

impl Action {
    fn of(shown: &Shown) -> &'static [Action] {
        match shown {
            Shown::Project => {
                &[Action::Open, Action::Rename, Action::ShowInFolder, Action::FindAgain, Action::Unlink, Action::Delete]
            }
            Shown::Folder(..) => &[Action::Open, Action::Clip],
        }
    }

    /// Whether it can be done with `selected`.
    fn takes(self, selected: &[Entry]) -> bool {
        let all_there = selected.iter().all(|entry| entry.presence == Presence::Present);
        match self {
            Action::Open | Action::Delete => !selected.is_empty() && all_there,
            Action::Rename | Action::ShowInFolder => selected.len() == 1 && all_there,
            Action::FindAgain => selected.len() == 1 && !all_there,
            Action::Unlink | Action::Clip => !selected.is_empty(),
        }
    }

    fn label(self) -> &'static str {
        t(match self {
            Action::Open => tr_mark!("office.pc_open"),
            Action::Rename => tr_mark!("office.pc_rename"),
            Action::ShowInFolder => tr_mark!("office.pc_show_in_folder"),
            Action::FindAgain => tr_mark!("office.pc_find_again"),
            Action::Unlink => tr_mark!("office.pc_unlink"),
            Action::Delete => tr_mark!("office.pc_delete"),
            Action::Clip => tr_mark!("office.pc_clip"),
        })
    }
}

pub(super) struct Files {
    host: &'static dyn ViewHost,
    /// The computer's focus: what takes the keys while no name is written.
    focus: FocusHandle,
    look: Look,
    shown: Shown,
    selected: HashSet<ItemKey>,
    errand: Errand,
    /// What was done last, for the user to read until they do something else.
    note: Option<SharedString>,
    scroll: UniformListScrollHandle,
    /// What the thumbnails here are asked for by.
    thumbnails: Option<thumbnails::Viewer>,
}

impl EventEmitter<Wish> for Files {}

/// Where the user wants to go from here.
impl EventEmitter<Visit> for Files {}

impl Files {
    pub(super) fn new(host: &'static dyn ViewHost, focus: FocusHandle, cx: &mut Context<Self>) -> Files {
        Files {
            host,
            focus,
            look: Look::Light,
            shown: Shown::Project,
            selected: HashSet::new(),
            errand: Errand::None,
            note: None,
            scroll: UniformListScrollHandle::new(),
            thumbnails: thumbnails::Viewer::of_entity(host, cx),
        }
    }

    pub(super) fn set_look(&mut self, look: Look, cx: &mut Context<Self>) {
        self.look = look;
        cx.notify();
    }

    pub(super) fn visit(&mut self, visit: Visit, cx: &mut Context<Self>) {
        match visit {
            Visit::Look | Visit::Frames => {}
            Visit::Files => {
                self.errand = Errand::None;
                self.show_project(cx);
            }
            Visit::File(file) => {
                self.errand = Errand::None;
                self.show_project(cx);
                self.selected.insert(file.key(self.host.path_case()));
                self.scroll_to_selected(cx);
            }
            Visit::Place(item) => self.show_where(&item, cx),
            Visit::Picture(frame) => {
                self.errand = Errand::Picture(frame);
                let now = keeper(cx).office(cx).frames.picture(frame).filter(|picture| picture.is_local()).cloned();
                let folder = |kind| self.host.locations(cx).iter().find(|at| at.kind == kind).map(|at| at.path.clone());
                let pictures = folder(LocationKind::Pictures).or_else(|| self.host.home(cx));
                match (now, pictures) {
                    (Some(now), _) => self.show_where(&now, cx),
                    (None, Some(pictures)) => self.show_folder(pictures, None, cx),
                    (None, None) => {}
                }
            }
        }
        cx.notify();
    }

    /// Starts anew with something else to look at.
    fn show(&mut self, shown: Shown, cx: &mut Context<Self>) {
        self.shown = shown;
        self.selected.clear();
        self.note = None;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
    }

    /// Shows the files of the current project. A picture may be among them.
    fn show_project(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.errand, Errand::Picture(_)) {
            self.errand = Errand::None;
        }
        self.show(Shown::Project, cx);
        if let Some(project) = current(cx).project() {
            look_for_files(project, cx);
        }
    }

    /// Shows a folder, with `select` selected once it is read.
    fn show_folder(&mut self, folder: LocalPath, select: Option<ItemPath>, cx: &mut Context<Self>) {
        if !self.errand.goes_along() {
            self.errand = Errand::None;
        }
        self.show(Shown::Folder(folder.clone(), Contents::Reading), cx);
        let (reader, read) = (self.host.dir_reader(), folder.clone());
        let work = move || {
            let mut entries = Vec::new();
            let result = reader.read_dir(&read, &mut |name, meta| {
                entries.push((ItemPath::Local(read.join(name)), meta.kind));
            });
            result.map(|()| entries).map_err(|e| e.to_string())
        };
        filemar_ui_base::worker::run(cx, "office-folder", work, move |this, result, cx| {
            let Shown::Folder(shown, contents) = &mut this.shown else { return };
            if *shown != folder {
                return;
            }
            *contents = match result {
                Some(Ok(items)) => {
                    let entries = items.into_iter().map(|(path, kind)| Entry::new(path, kind, Presence::Present));
                    let mut entries: Vec<Entry> = entries.collect();
                    entries.sort_by(|a, b| {
                        let folders = Reverse(a.kind.is_folder()).cmp(&Reverse(b.kind.is_folder()));
                        folders.then_with(|| natural_cmp(&a.name, &b.name))
                    });
                    Contents::Read(entries.into())
                }
                Some(Err(reason)) => Contents::Failed(reason.into()),
                None => Contents::Read(Rc::new([])),
            };
            if let Some(select) = select {
                this.selected.insert(select.key(this.host.path_case()));
                this.scroll_to_selected(cx);
            }
            cx.notify();
        });
    }

    /// The current project, while its files are shown.
    pub(super) fn shown_project<'a>(&self, cx: &'a App) -> Option<&'a Project> {
        match self.shown {
            Shown::Project => project(cx),
            Shown::Folder(..) => None,
        }
    }

    fn entries(&self, cx: &App) -> Rc<[Entry]> {
        match &self.shown {
            Shown::Folder(_, Contents::Read(entries)) => entries.clone(),
            Shown::Project => {
                let files = self.shown_project(cx).into_iter().flat_map(|project| project.files.iter());
                files.map(|file| Entry::new(file.path().clone(), file.kind(), file.presence())).collect()
            }
            Shown::Folder(..) => Rc::new([]),
        }
    }

    fn is_selected(&self, entry: &Entry) -> bool {
        self.selected.contains(&entry.path.key(self.host.path_case()))
    }

    fn selected_entries(&self, cx: &App) -> Vec<Entry> {
        self.entries(cx).iter().filter(|entry| self.is_selected(entry)).cloned().collect()
    }

    fn scroll_to_selected(&self, cx: &App) {
        if let Some(index) = self.entries(cx).iter().position(|entry| self.is_selected(entry)) {
            self.scroll.scroll_to_item(index, ScrollStrategy::Center);
        }
    }

    fn click(&mut self, path: &ItemPath, event: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        const DOUBLE: usize = 2;
        window.focus(&self.focus, cx);
        self.end_question();
        self.note = None;
        let key = path.key(self.host.path_case());
        if event.modifiers().control {
            if !self.selected.remove(&key) {
                self.selected.insert(key);
            }
        } else {
            self.selected = HashSet::from([key]);
            if event.click_count() == DOUBLE {
                self.use_selected(window, cx);
            }
        }
        cx.notify();
    }

    /// Another selection answers a question about the last one with no.
    fn end_question(&mut self) {
        if matches!(self.errand, Errand::Delete | Errand::Rename(_)) {
            self.errand = Errand::None;
        }
    }

    /// Selects the entry `step` further down.
    fn step(&mut self, step: isize, cx: &mut Context<Self>) {
        let entries = self.entries(cx);
        let Some(last) = entries.len().checked_sub(1) else { return };
        let now = entries.iter().position(|entry| self.is_selected(entry));
        let next = now.map_or(0, |now| now.saturating_add_signed(step).min(last));
        self.end_question();
        self.selected = HashSet::from([entries[next].path.key(self.host.path_case())]);
        self.scroll.scroll_to_item(next, ScrollStrategy::Nearest);
        cx.notify();
    }

    /// A key that no field took; returns whether it did something.
    pub(super) fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match event.keystroke.key.as_str() {
            "down" => self.step(1, cx),
            "up" => self.step(-1, cx),
            "enter" => self.use_selected(window, cx),
            "f2" => self.act(Action::Rename, window, cx),
            "delete" => self.act(Action::Unlink, window, cx),
            "backspace" => self.go_up(cx),
            "escape" => {
                if matches!(self.errand, Errand::None) {
                    return false;
                }
                self.give_up(cx);
            }
            _ => return false,
        }
        true
    }

    /// Ends the errand without having done it.
    fn give_up(&mut self, cx: &mut Context<Self>) {
        if matches!(std::mem::replace(&mut self.errand, Errand::None), Errand::Picture(_)) {
            cx.emit(Visit::Frames);
        }
        cx.notify();
    }

    /// Opens what is selected, or takes it if it is the picture that is chosen.
    fn use_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.take_picture(cx) {
            self.act(Action::Open, window, cx);
        }
    }

    /// Puts the selected picture into the frame one is chosen for; returns whether there are both.
    fn take_picture(&mut self, cx: &mut Context<Self>) -> bool {
        let Errand::Picture(frame) = self.errand else { return false };
        let [picture] = &self.selected_entries(cx)[..] else { return false };
        if !picture.is_picture() {
            return false;
        }
        change(cx, |office| office.frames.put(frame, picture.path.clone()));
        self.errand = Errand::None;
        cx.emit(Visit::Frames);
        true
    }

    fn go_up(&mut self, cx: &mut Context<Self>) {
        if let Shown::Folder(folder, _) = &self.shown
            && let Some(above) = folder.folder()
        {
            let from = ItemPath::Local(folder.clone());
            self.show_folder(above, Some(from), cx);
        }
    }

    fn act(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        let selected = self.selected_entries(cx);
        if !Action::of(&self.shown).contains(&action) || !action.takes(&selected) {
            return;
        }
        self.note = None;
        match action {
            Action::Open => self.open(selected, cx),
            Action::Rename => self.write_name(&selected[0], window, cx),
            Action::ShowInFolder => self.show_where(&selected[0].path, cx),
            Action::FindAgain => {
                if let Some(project) = self.shown_project(cx).map(Project::id) {
                    self.errand = Errand::FindAgain(project, selected[0].path.clone());
                }
            }
            Action::Unlink => self.unlink(&selected, cx),
            Action::Delete => self.errand = Errand::Delete,
            Action::Clip => self.clip(&selected, cx),
        }
        cx.notify();
    }

    /// Goes into a single folder, opens files with their programs, and shows folders on servers in filemar itself.
    fn open(&mut self, selected: Vec<Entry>, cx: &mut Context<Self>) {
        let (folders, files): (Vec<Entry>, Vec<Entry>) = selected.into_iter().partition(|entry| entry.kind.is_folder());
        if !files.is_empty() {
            cx.emit(Wish::OpenFiles(files.into_iter().map(|entry| entry.path).collect()));
        }
        if let [folder] = &folders[..] {
            match &folder.path {
                ItemPath::Local(path) => self.show_folder(path.clone(), None, cx),
                ItemPath::Remote(_) => cx.emit(Wish::OpenPlace(Place::from(folder.path.clone()))),
            }
        }
    }

    /// Shows an item in the folder it lies in.
    fn show_where(&mut self, item: &ItemPath, cx: &mut Context<Self>) {
        match item.parent() {
            Some(ItemPath::Local(folder)) => self.show_folder(folder, Some(item.clone()), cx),
            Some(folder @ ItemPath::Remote(_)) => cx.emit(Wish::OpenPlace(Place::from(folder))),
            None => {}
        }
    }

    fn unlink(&mut self, selected: &[Entry], cx: &mut Context<Self>) {
        let Some(project) = self.shown_project(cx).map(Project::id) else { return };
        let case = self.host.path_case();
        change(cx, |office| {
            if let Some(project) = office.project_mut(project) {
                for entry in selected {
                    project.files.remove(&entry.path, case);
                }
            }
        });
        self.errand = Errand::None;
        self.selected.clear();
        self.note = Some(t("office.pc_unlinked").into());
    }

    fn clip(&mut self, selected: &[Entry], cx: &mut Context<Self>) {
        let Some(clip) = current(cx).project().and_then(|project| Clip::to(project, self.host.path_case(), cx)) else {
            return;
        };
        let items: Vec<DraggedItem> = selected.iter().map(Entry::dragged).collect();
        self.note = Some(match clip.add(&items, cx) {
            0 => t("office.pc_clipped_already").into(),
            added => tn!("office.pc_clipped", added).into(),
        });
    }

    /// What a drag that starts at the entry at `path` carries: all that is selected if it is, else only that entry.
    /// What is missing cannot be dragged.
    fn dragged(&self, path: &ItemPath, cx: &App) -> Vec<DraggedItem> {
        let entries = self.entries(cx);
        let Some(pressed) = entries.iter().find(|entry| entry.path == *path) else { return Vec::new() };
        let with_selected = self.is_selected(pressed);
        let taken = |entry: &&Entry| if with_selected { self.is_selected(entry) } else { entry.path == *path };
        let there = entries.iter().filter(taken).filter(|entry| entry.presence == Presence::Present);
        there.map(Entry::dragged).collect()
    }

    /// The selected entry is the missing file a place is looked for.
    fn found_again(&mut self, cx: &mut Context<Self>) {
        let Errand::FindAgain(project, from) = &self.errand else { return };
        let [found] = &self.selected_entries(cx)[..] else { return };
        let (project, from, to, case) = (*project, from.clone(), found.path.clone(), self.host.path_case());
        change(cx, |office| {
            if let Some(project) = office.project_mut(project) {
                project.files.relocate(&from, to.clone(), case);
            }
        });
        self.show_project(cx);
        self.selected.insert(to.key(case));
    }

    /// Deletes the selected files for good, after the user was asked.
    fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let items = self.selected_entries(cx).into_iter().map(|entry| entry.path).collect();
        self.errand = Errand::None;
        disk(cx).delete(items, window, cx);
        cx.notify();
    }

    fn write_name(&mut self, entry: &Entry, window: &mut Window, cx: &mut Context<Self>) {
        let name = entry.name.to_string();
        let stem = rename_selection(&name, NameShape::of(entry.kind), None);
        let input = cx.new(|cx| {
            let mut input = TextInput::new(window, cx);
            input.set_text(name, cx);
            input.select(stem, cx);
            input
        });
        let written = cx.subscribe_in(&input, window, Self::name_written);
        // Focused after the row that holds it was laid out: a field that is not there loses the focus at once.
        let field = input.clone();
        window.defer(cx, move |window, cx| window.focus(&gpui::Focusable::focus_handle(&field, cx), cx));
        self.errand = Errand::Rename(NameField { item: entry.path.clone(), input, problem: None, _written: written });
    }

    fn name_written(
        &mut self,
        input: &Entity<TextInput>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Errand::Rename(field) = &mut self.errand else { return };
        let name: Result<FileName, NameProblem> = disk(cx).file_name(input.read(cx).text());
        match event {
            InputEvent::Changed => field.problem = name.err(),
            InputEvent::Submit => {
                let Ok(name) = name else { return };
                let renaming = Renaming { item: field.item.clone(), name, course: Course::New };
                self.errand = Errand::None;
                window.focus(&self.focus, cx);
                if renaming.renamed().is_some_and(|to| to != renaming.item) {
                    self.selected = renaming.renamed().map(|to| to.key(self.host.path_case())).into_iter().collect();
                    disk(cx).rename(renaming, window, cx);
                }
            }
            InputEvent::Cancel => {
                self.errand = Errand::None;
                window.focus(&self.focus, cx);
            }
            InputEvent::Blur => self.errand = Errand::None,
            InputEvent::Key(_) | InputEvent::BackTab | InputEvent::Paste => return,
        }
        cx.notify();
    }

    /// The projects and the disk's folders to go to.
    fn places(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        const WIDTH: f32 = 190.0;
        const DOT: f32 = 9.0;
        let colors = self.look.colors();
        let place = |id: (&'static str, usize), chosen: bool| {
            div()
                .id(id)
                .flex()
                .flex_none()
                .items_center()
                .gap(px(7.0))
                .h(px(25.0))
                .px(px(7.0))
                .rounded(px(4.0))
                .cursor_pointer()
                .hover(|style| style.bg(colors.inks.hover))
                .bg(if chosen { colors.selected } else { hex_alpha(0x000000, 0.0) })
        };
        let heading = |text: &'static str| {
            div().flex_none().px(px(7.0)).pt(px(6.0)).text_size(px(11.5)).text_color(colors.inks.soft).child(text)
        };
        let tags = &self.host.prefs(cx).tags;
        let projects: Vec<AnyElement> = keeper(cx)
            .office(cx)
            .projects_by_rank()
            .into_iter()
            .enumerate()
            .map(|(index, project)| {
                let id = project.id();
                let show = cx.listener(move |this: &mut Self, _, _, cx| {
                    take_up(Board::Project(id), cx);
                    this.show_project(cx);
                });
                let badge = Badge::of(Some(project), tags);
                let dot = div().size(px(DOT)).flex_none().rounded_full().bg(badge.color);
                let is_shown = matches!(self.shown, Shown::Project) && current(cx) == Board::Project(id);
                place(("project", index), is_shown)
                    .on_click(show)
                    .child(dot)
                    .child(div().min_w_0().truncate().child(badge.name))
                    .into_any_element()
            })
            .collect();
        let folders: Vec<AnyElement> = self
            .host
            .locations(cx)
            .iter()
            .enumerate()
            .map(|(index, location)| {
                let path = location.path.clone();
                let chosen = matches!(&self.shown, Shown::Folder(shown, _) if *shown == path);
                let show = cx.listener(move |this: &mut Self, _, _, cx| this.show_folder(path.clone(), None, cx));
                place(("folder", index), chosen)
                    .on_click(show)
                    .child(item_icon(ItemKind::Folder, LINE_ICON, colors))
                    .child(div().min_w_0().truncate().child(location.label().into_owned()))
                    .into_any_element()
            })
            .collect();
        div()
            .id("places")
            .w(px(WIDTH))
            .flex_none()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .p(px(5.0))
            .border_r_1()
            .border_color(colors.line)
            .child(heading(t("office.pc_projects")))
            .children(projects)
            .child(heading(t("office.pc_folders")))
            .children(folders)
    }

    /// Which folder is shown. The name of the project stands above all pages.
    fn folder_head(&self, cx: &mut Context<Self>) -> Option<Div> {
        let Shown::Folder(folder, _) = &self.shown else { return None };
        let inks = self.look.colors().inks;
        let up = folder.folder().map(|_| {
            let go = cx.listener(|this: &mut Self, _, _, cx| this.go_up(cx));
            inks.text_button("folder-up", None, t("office.pc_up"), Choice::Open, go).h(px(24.0))
        });
        let path = folder.as_path().display().to_string();
        let head = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .h(px(34.0))
            .px(px(12.0))
            .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).child(path))
            .children(up);
        Some(head)
    }

    /// The buttons for what can be done with the selected entries, or what the user is asked in their place.
    fn tools(&self, cx: &mut Context<Self>) -> Div {
        let colors = self.look.colors();
        let inks = colors.inks;
        let bar = div().flex().flex_none().items_center().gap(px(2.0)).h(px(32.0)).px(px(6.0));
        let bar = bar.border_b_1().border_color(colors.line);
        let selected = self.selected_entries(cx);
        let cancel = cx.listener(|this: &mut Self, _, _, cx| this.give_up(cx));
        let cancel = inks.text_button("cancel", None, t("office.pc_cancel"), Choice::Open, cancel).h(px(25.0));
        match &self.errand {
            Errand::Delete => {
                let delete = cx.listener(|this: &mut Self, _, window, cx| this.delete(window, cx));
                let delete = button_over("delete-for-good", hex(0xA02216), delete)
                    .h(px(25.0))
                    .px(px(12.0))
                    .bg(SIGNAL_RED)
                    .text_color(hex(0xFFFFFF))
                    .child(tn!("office.pc_delete_for_good", selected.len()));
                bar.child(delete).child(cancel)
            }
            Errand::FindAgain(_, from) => {
                let take = cx.listener(|this: &mut Self, _, _, cx| this.found_again(cx));
                let is_folder = matches!(self.shown, Shown::Folder(..));
                let take = (is_folder && selected.len() == 1)
                    .then(|| inks.text_button("found", None, t("office.pc_found"), Choice::Chosen, take).h(px(25.0)));
                let name = from.name().unwrap_or_default().into_owned();
                let ask = div().px(px(6.0)).min_w_0().truncate().child(tf!("office.pc_where_is", name));
                bar.child(ask).children(take).child(cancel)
            }
            Errand::Picture(frame) => {
                let take = cx.listener(|this: &mut Self, _, _, cx| _ = this.take_picture(cx));
                let is_picture = matches!(&selected[..], [entry] if entry.is_picture());
                let take = is_picture.then(|| {
                    inks.text_button("take", None, t("office.pc_take_picture"), Choice::Chosen, take).h(px(25.0))
                });
                let ask = tf!("office.pc_which_picture", frame.number());
                bar.child(div().px(px(6.0)).min_w_0().truncate().child(ask)).children(take).child(cancel)
            }
            Errand::Rename(NameField { problem: Some(problem), .. }) => {
                bar.child(div().px(px(6.0)).text_color(colors.problem).child(problem.message()))
            }
            Errand::Rename(_) | Errand::None => {
                let says = |text: SharedString| div().px(px(6.0)).min_w_0().truncate().child(text);
                let note = self.note.clone().map(|note| says(note).font_weight(FontWeight::SEMIBOLD));
                if selected.is_empty() {
                    let hint = || says(t("office.pc_select_first").into()).text_color(inks.soft);
                    return bar.children(note.or_else(|| (!self.entries(cx).is_empty()).then(hint)));
                }
                let target = self.clip_target(cx);
                let actions = Action::of(&self.shown).iter().enumerate().filter_map(|(index, &action)| {
                    let label = match (action, &target) {
                        (Action::Clip, Some(project)) => tf!("office.pc_clip_to", project),
                        (Action::Clip, None) => return None,
                        _ => action.label().to_owned(),
                    };
                    let act = cx.listener(move |this: &mut Self, _, window, cx| this.act(action, window, cx));
                    let button = || inks.text_button(("action", index), None, label, Choice::Open, act).h(px(25.0));
                    action.takes(&selected).then(button)
                });
                bar.children(actions.collect::<Vec<_>>()).children(note)
            }
        }
    }

    /// The name of the project a folder's files are clipped to.
    fn clip_target(&self, cx: &App) -> Option<String> {
        Some(project(cx)?.name.to_string())
    }

    /// What is said where no entry is to be seen.
    fn empty_text(&self, cx: &App) -> SharedString {
        match &self.shown {
            Shown::Project if project(cx).is_none() => t("office.pc_no_project").into(),
            Shown::Project => t("office.pc_no_files").into(),
            Shown::Folder(_, Contents::Reading) => t("office.pc_reading").into(),
            Shown::Folder(_, Contents::Failed(reason)) => reason.clone(),
            Shown::Folder(_, Contents::Read(_)) => t("office.pc_empty").into(),
        }
    }

    fn rows(&self, range: Range<usize>, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let entries = self.entries(cx);
        let rows: Vec<(usize, &Entry)> = entries.iter().enumerate().skip(range.start).take(range.len()).collect();
        let mut pictures = self.pictures(&rows, window, cx);
        rows.into_iter().map(|(index, entry)| self.row(index, entry, pictures.remove(&index), cx)).collect()
    }

    /// The thumbnails of those of `rows` that have one, by the index of the row.
    fn pictures(&self, rows: &[(usize, &Entry)], window: &Window, cx: &mut App) -> HashMap<usize, Icon> {
        let Some(viewer) = self.thumbnails else { return HashMap::new() };
        let (indices, paths): (Vec<usize>, Vec<&LocalPath>) =
            rows.iter().filter_map(|(index, entry)| Some((*index, entry.pictured()?))).unzip();
        let pixels = (THUMBNAIL * window.scale_factor()).round() as u32;
        let icons = thumbnails(&paths, pixels, viewer, self.host, cx);
        indices.into_iter().zip(icons).filter_map(|(index, icon)| Some((index, icon?))).collect()
    }

    fn row(&self, index: usize, entry: &Entry, picture: Option<Icon>, cx: &mut Context<Self>) -> AnyElement {
        let colors = self.look.colors();
        let path = entry.path.clone();
        let click = cx.listener(move |this: &mut Self, event: &ClickEvent, window, cx| {
            this.click(&path, event, window, cx);
        });
        let field = match &self.errand {
            Errand::Rename(field) if field.item == entry.path => Some(field.input.clone()),
            _ => None,
        };
        let is_written = field.is_some();
        let name = match field {
            Some(input) => div()
                .flex_1()
                .min_w_0()
                .h(px(22.0))
                .px(px(4.0))
                // White in the dark too: the field's caret is made for the program's own colors.
                .bg(hex(0xFFFFFF))
                .text_color(hex(0x23262B))
                .border_1()
                .border_color(PALE)
                .child(input),
            None => div().flex_1().min_w_0().truncate().child(entry.name.clone()),
        };
        let is_clipped =
            || project(cx).is_some_and(|project| project.files.contains(&entry.path, self.host.path_case()));
        let remark = match (&self.shown, entry.presence) {
            (Shown::Project, Presence::Missing) => Some(t("office.file_missing").to_owned()),
            (Shown::Project, Presence::Present) => entry.path.parent().map(|folder| folder.to_string()),
            (Shown::Folder(..), _) => is_clipped().then(|| t("office.pc_is_clipped").to_owned()),
        };
        let row = div()
            .id(("file", index))
            .w_full()
            .h(px(ROW_HEIGHT))
            .px(px(10.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .when_selected(self.is_selected(entry), colors)
            .opacity(match entry.presence {
                Presence::Present => 1.0,
                Presence::Missing => 0.5,
            })
            .on_click(click)
            .child(sight(entry.kind, picture, colors))
            .child(name)
            .children(remark.map(|remark| {
                div()
                    .max_w(relative(0.4))
                    .min_w_0()
                    .truncate()
                    .text_size(px(11.5))
                    .text_color(colors.inks.soft)
                    .child(remark)
            }));
        if is_written || entry.presence == Presence::Missing {
            return row.into_any_element();
        }
        let (files, path) = (cx.entity(), entry.path.clone());
        disk(cx).drag_out(row, Rc::new(move |cx| files.read(cx).dragged(&path, cx))).into_any_element()
    }
}

/// What a row shows of its file: the thumbnail, or else the symbol of its kind. Both take the same room.
fn sight(kind: ItemKind, picture: Option<Icon>, colors: &'static Colors) -> impl IntoElement {
    let room = div().flex().flex_none().items_center().justify_center().size(px(THUMBNAIL));
    match picture {
        Some(picture) => room.child(img(picture.image).size_full().object_fit(ObjectFit::ScaleDown)),
        None => room.child(item_icon(kind, SYMBOL, colors)),
    }
}

/// How a row shows that it is selected.
trait SelectedRow {
    fn when_selected(self, selected: bool, colors: &'static Colors) -> Self;
}

impl SelectedRow for gpui::Stateful<Div> {
    fn when_selected(self, selected: bool, colors: &'static Colors) -> Self {
        if selected { self.bg(colors.selected) } else { self.hover(|style| style.bg(colors.row_hover)) }
    }
}

/// The current project, unless that is what belongs to none.
fn project(cx: &App) -> Option<&Project> {
    keeper(cx).office(cx).project(current(cx).project()?)
}

/// Changes the office as one change of its own.
pub(super) fn change(cx: &mut App, mut f: impl FnMut(&mut Office)) {
    keeper(cx).change(ChangeId::new(), &mut f, cx);
}

/// The usual size of a symbol in a line of text.
pub(super) const LINE_ICON: f32 = 18.0;

pub(super) fn item_icon(kind: ItemKind, size: f32, colors: &Colors) -> impl IntoElement {
    let color = if kind.is_folder() { colors.folder } else { colors.file };
    icon(size, color, move |p| {
        p.set_scale(size / LINE_ICON);
        if kind.is_folder() {
            p.fill(&[(-6.5, 5.0), (-6.5, -5.0), (-1.5, -5.0), (0.5, -3.0), (6.5, -3.0), (6.5, 5.0)]);
        } else {
            p.outline(&[(-4.5, 6.5), (-4.5, -6.5), (1.5, -6.5), (4.5, -3.5), (4.5, 6.5)]);
        }
    })
}

impl Render for Files {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.entries(cx).len();
        let list = if count == 0 {
            let text = div().p(px(18.0)).text_color(self.look.colors().inks.soft).child(self.empty_text(cx));
            div().flex_1().min_w_0().child(text).into_any_element()
        } else {
            let rows = cx.processor(|this: &mut Self, range: Range<usize>, window, cx| this.rows(range, window, cx));
            uniform_list("files", count, rows).track_scroll(&self.scroll).flex_1().min_w_0().h_full().into_any_element()
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .children(self.folder_head(cx))
            .child(self.tools(cx))
            .child(div().flex().flex_1().min_h_0().child(self.places(cx)).child(list))
    }
}

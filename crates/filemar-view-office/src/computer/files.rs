//! The computer's window with files and folders ([`Files`]): those of a project, wherever they lie, or all that a
//! folder of the disk holds. A project's files are opened, renamed, taken out of it, looked for again or deleted here,
//! new ones are made, and a folder's are clipped to a project. All can be dragged out.

use super::look::{Colors, Look};
use super::{PALE, Visit, Wish};
use crate::board::paper::frame_color;
use crate::clip::Clip;
use crate::disk::{disk, look_for_files};
use crate::editor::parts::{Choice, button_over};
use crate::keeper::keeper;
use crate::model::{ChangeId, Course, Office, Presence, Project, ProjectId, Renaming};
use filemar_fs::listing::{ItemKind, natural_cmp};
use filemar_fs::new_item::{NewEntry, NotCreated};
use filemar_fs::path::{FileName, ItemKey, ItemPath, LocalPath, NameProblem, NameShape, Place, rename_selection};
use filemar_i18n::{t, tf, tn, tr_mark};
use filemar_ui_base::color::{SIGNAL_RED, hex, hex_alpha};
use filemar_ui_base::pen::icon;
use filemar_view::view_host::{LocationKind, ViewHost};
use filemar_view::view_roles::DraggedItem;
use gpui::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Div, Entity, EventEmitter, FocusHandle, FontWeight,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Render, ScrollStrategy, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, UniformListScrollHandle, Window, div, px, uniform_list,
};
use gpui_text_input::{InputEvent, TextInput};
use std::cmp::Reverse;
use std::collections::HashSet;
use std::ops::Range;
use std::rc::Rc;

const ROW_HEIGHT: f32 = 27.0;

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
    /// There is no project yet and no folder was chosen.
    Nothing,
    Project(ProjectId),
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
            Shown::Nothing => &[],
            Shown::Project(_) => {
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
    /// The project shown last, which a folder's files are clipped to.
    project: Option<ProjectId>,
    selected: HashSet<ItemKey>,
    errand: Errand,
    /// What was done last, for the user to read until they do something else.
    note: Option<SharedString>,
    scroll: UniformListScrollHandle,
}

impl EventEmitter<Wish> for Files {}

impl Files {
    pub(super) fn new(host: &'static dyn ViewHost, focus: FocusHandle, _: &mut Context<Self>) -> Files {
        Files {
            host,
            focus,
            look: Look::Light,
            shown: Shown::Nothing,
            project: None,
            selected: HashSet::new(),
            errand: Errand::None,
            note: None,
            scroll: UniformListScrollHandle::new(),
        }
    }

    pub(super) fn set_look(&mut self, look: Look, cx: &mut Context<Self>) {
        self.look = look;
        cx.notify();
    }

    pub(super) fn visit(&mut self, visit: Visit, cx: &mut Context<Self>) {
        match visit {
            Visit::Look if matches!(self.shown, Shown::Nothing) => {
                let first = keeper(cx).office(cx).projects_by_rank().first().map(|project| project.id());
                if let Some(project) = first {
                    self.show_project(project, cx);
                }
            }
            Visit::Look => {}
            Visit::Project(project) => self.show_project(project, cx),
            Visit::File(project, file) => {
                self.show_project(project, cx);
                self.selected.insert(file.key(self.host.path_case()));
                self.scroll_to_selected(cx);
            }
            Visit::Place(item) => self.show_where(&item, cx),
        }
    }

    /// Starts anew with something else to look at.
    fn show(&mut self, shown: Shown, cx: &mut Context<Self>) {
        self.shown = shown;
        self.selected.clear();
        self.note = None;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
    }

    fn show_project(&mut self, project: ProjectId, cx: &mut Context<Self>) {
        self.errand = Errand::None;
        self.project = Some(project);
        self.show(Shown::Project(project), cx);
        look_for_files(project, cx);
    }

    /// Shows a folder, with `select` selected once it is read. Looking for a file goes on there.
    fn show_folder(&mut self, folder: LocalPath, select: Option<ItemPath>, cx: &mut Context<Self>) {
        if !matches!(self.errand, Errand::FindAgain(..)) {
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

    /// The shown project, while there is one.
    pub(super) fn shown_project<'a>(&self, cx: &'a App) -> Option<&'a Project> {
        match self.shown {
            Shown::Project(project) => keeper(cx).office(cx).project(project),
            Shown::Nothing | Shown::Folder(..) => None,
        }
    }

    fn entries(&self, cx: &App) -> Rc<[Entry]> {
        match &self.shown {
            Shown::Folder(_, Contents::Read(entries)) => entries.clone(),
            Shown::Project(_) => {
                let files = self.shown_project(cx).into_iter().flat_map(|project| project.files.iter());
                files.map(|file| Entry::new(file.path().clone(), file.kind(), file.presence())).collect()
            }
            Shown::Nothing | Shown::Folder(..) => Rc::new([]),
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
                self.act(Action::Open, window, cx);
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
            "enter" => self.act(Action::Open, window, cx),
            "f2" => self.act(Action::Rename, window, cx),
            "delete" => self.act(Action::Unlink, window, cx),
            "backspace" => self.go_up(cx),
            "escape" => {
                if matches!(self.errand, Errand::None) {
                    return false;
                }
                self.errand = Errand::None;
                cx.notify();
            }
            _ => return false,
        }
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
                if let Shown::Project(project) = self.shown {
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
        let Shown::Project(project) = self.shown else { return };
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
        let Some(clip) = self.project.and_then(|project| Clip::to(project, self.host.path_case(), cx)) else { return };
        let items: Vec<DraggedItem> = selected.iter().map(Entry::dragged).collect();
        self.note = Some(match clip.add(&items, cx) {
            0 => t("office.pc_clipped_already").into(),
            added => tn!("office.pc_clipped", added).into(),
        });
    }

    /// The folder a new file of the shown project is made in: the project's own, else the user's documents.
    fn folder_for_new(&self, cx: &App) -> Option<LocalPath> {
        let project = self.shown_project(cx)?;
        let of_kind = |kind| {
            let location = self.host.locations(cx).iter().find(|location| location.kind == kind);
            location.map(|location| location.path.clone())
        };
        project.files.home().or_else(|| of_kind(LocationKind::Documents)).or_else(|| of_kind(LocationKind::Home))
    }

    /// Makes a new file or folder for the shown project, clips it to it and lets the user write its name.
    fn create(&mut self, entry: NewEntry, window: &mut Window, cx: &mut Context<Self>) {
        let Shown::Project(project) = self.shown else { return };
        let Some(folder) = self.folder_for_new(cx) else { return };
        let new = entry.item();
        let kind = new.kind();
        let work = move || new.create(folder.as_path(), entry.name());
        filemar_ui_base::worker::run_in(window, cx, "office-new", work, move |this, created, window, cx| {
            match created {
                Some(Ok(path)) => {
                    let path = ItemPath::Local(LocalPath::from_system(path));
                    this.created(project, Entry::new(path, kind, Presence::Present), window, cx);
                }
                Some(Err(NotCreated { name, error })) => {
                    this.note = Some(tf!("list.cannot_create", name, error).into());
                }
                None => {}
            }
            cx.notify();
        });
    }

    fn created(&mut self, project: ProjectId, entry: Entry, window: &mut Window, cx: &mut Context<Self>) {
        let case = self.host.path_case();
        if let Some(clip) = Clip::to(project, case, cx) {
            clip.add(&[entry.dragged()], cx);
        }
        // The user may have gone on to something else meanwhile.
        if matches!(self.shown, Shown::Project(shown) if shown == project) {
            self.note = None;
            self.selected = HashSet::from([entry.path.key(case)]);
            self.scroll_to_selected(cx);
            self.write_name(&entry, window, cx);
        }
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
        self.show_project(project, cx);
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
                let show = cx.listener(move |this: &mut Self, _, _, cx| this.show_project(id, cx));
                let dot = div().size(px(DOT)).flex_none().rounded_full().bg(frame_color(&project.tags, tags));
                place(("project", index), matches!(self.shown, Shown::Project(shown) if shown == id))
                    .on_click(show)
                    .child(dot)
                    .child(div().min_w_0().truncate().child(project.name.to_string()))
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
                    .child(item_icon(ItemKind::Folder, colors))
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

    fn title(&self, cx: &App) -> SharedString {
        if let Some(note) = &self.note {
            return note.clone();
        }
        match &self.shown {
            Shown::Nothing => t("office.files").into(),
            Shown::Project(_) => {
                self.shown_project(cx).map(|project| project.name.to_string()).unwrap_or_default().into()
            }
            Shown::Folder(folder, _) => folder.as_path().display().to_string().into(),
        }
    }

    fn head(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let inks = self.look.colors().inks;
        let up = match &self.shown {
            Shown::Folder(folder, _) if folder.folder().is_some() => {
                let go = cx.listener(|this: &mut Self, _, _, cx| this.go_up(cx));
                Some(inks.text_button("folder-up", None, t("office.pc_up"), Choice::Open, go).h(px(24.0)))
            }
            Shown::Nothing | Shown::Project(_) | Shown::Folder(..) => None,
        };
        let new = |id: &'static str, label: &'static str, entry: NewEntry| {
            let make = cx.listener(move |this: &mut Self, _, window, cx| this.create(entry, window, cx));
            inks.text_button(id, None, label, Choice::Open, make).h(px(24.0))
        };
        let new = self.folder_for_new(cx).is_some().then(|| {
            [
                new("new-text", t("office.pc_new_text"), NewEntry::TextDocument),
                new("new-folder", t("office.pc_new_folder"), NewEntry::Folder),
            ]
        });
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .h(px(34.0))
            .px(px(12.0))
            .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).child(self.title(cx)))
            .children(up)
            .children(new.into_iter().flatten())
    }

    /// The buttons for what can be done, or what the user is asked in their place.
    fn tools(&self, cx: &mut Context<Self>) -> Div {
        let colors = self.look.colors();
        let inks = colors.inks;
        let bar = div().flex().flex_none().items_center().gap(px(2.0)).h(px(32.0)).px(px(6.0));
        let bar = bar.border_b_1().border_color(colors.line);
        let selected = self.selected_entries(cx);
        let cancel = cx.listener(|this: &mut Self, _, _, cx| {
            this.errand = Errand::None;
            cx.notify();
        });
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
            Errand::Rename(NameField { problem: Some(problem), .. }) => {
                bar.child(div().px(px(6.0)).text_color(colors.problem).child(problem.message()))
            }
            Errand::Rename(_) | Errand::None => {
                let actions = Action::of(&self.shown).iter().enumerate().map(|(index, &action)| {
                    let act = cx.listener(move |this: &mut Self, _, window, cx| this.act(action, window, cx));
                    let label = match (action, self.clip_target(cx)) {
                        (Action::Clip, Some(project)) => tf!("office.pc_clip_to", project),
                        _ => action.label().to_owned(),
                    };
                    let takes = action.takes(&selected) && (action != Action::Clip || self.clip_target(cx).is_some());
                    let button = inks.text_button(("action", index), None, label, Choice::Open, act).h(px(25.0));
                    if takes { button } else { button.opacity(0.35).cursor_default() }
                });
                bar.children(actions.collect::<Vec<_>>())
            }
        }
    }

    /// The name of the project a folder's files are clipped to.
    fn clip_target(&self, cx: &App) -> Option<String> {
        Some(keeper(cx).office(cx).project(self.project?)?.name.to_string())
    }

    /// What is said where no entry is to be seen.
    fn empty_text(&self, cx: &App) -> SharedString {
        match &self.shown {
            Shown::Nothing => t("office.pc_no_project").into(),
            Shown::Project(_) if self.shown_project(cx).is_none() => t("office.pc_no_project").into(),
            Shown::Project(_) => t("office.pc_no_files").into(),
            Shown::Folder(_, Contents::Reading) => t("office.pc_reading").into(),
            Shown::Folder(_, Contents::Failed(reason)) => reason.clone(),
            Shown::Folder(_, Contents::Read(_)) => t("office.pc_empty").into(),
        }
    }

    fn rows(&self, range: Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let entries = self.entries(cx);
        let rows = entries.iter().enumerate().skip(range.start).take(range.len());
        rows.map(|(index, entry)| self.row(index, entry, cx)).collect()
    }

    fn row(&self, index: usize, entry: &Entry, cx: &mut Context<Self>) -> AnyElement {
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
        let is_clipped = || {
            let project = self.project.and_then(|id| keeper(cx).office(cx).project(id));
            project.is_some_and(|project| project.files.contains(&entry.path, self.host.path_case()))
        };
        let remark = match (&self.shown, entry.presence) {
            (Shown::Project(_), Presence::Missing) => Some(t("office.file_missing").to_owned()),
            (Shown::Project(_), Presence::Present) => entry.path.parent().map(|folder| folder.to_string()),
            (Shown::Folder(..), _) => is_clipped().then(|| t("office.pc_is_clipped").to_owned()),
            (Shown::Nothing, _) => None,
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
            .child(item_icon(entry.kind, colors))
            .child(name)
            .children(remark.map(|remark| {
                div()
                    .max_w(px(230.0))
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

/// How a row shows that it is selected.
trait SelectedRow {
    fn when_selected(self, selected: bool, colors: &'static Colors) -> Self;
}

impl SelectedRow for gpui::Stateful<Div> {
    fn when_selected(self, selected: bool, colors: &'static Colors) -> Self {
        if selected { self.bg(colors.selected) } else { self.hover(|style| style.bg(colors.row_hover)) }
    }
}

fn change(cx: &mut App, mut f: impl FnMut(&mut Office)) {
    keeper(cx).change(ChangeId::new(), &mut f, cx);
}

pub(super) fn item_icon(kind: ItemKind, colors: &Colors) -> impl IntoElement {
    const SIZE: f32 = 18.0;
    let color = if kind.is_folder() { colors.folder } else { colors.file };
    icon(SIZE, color, move |p| {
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
            let rows = cx.processor(|this: &mut Self, range: Range<usize>, _, cx| this.rows(range, cx));
            uniform_list("files", count, rows).track_scroll(&self.scroll).flex_1().min_w_0().h_full().into_any_element()
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(self.head(cx))
            .child(self.tools(cx))
            .child(div().flex().flex_1().min_h_0().child(self.places(cx)).child(list))
    }
}

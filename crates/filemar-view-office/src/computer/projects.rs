//! The computer's page with all projects ([`Projects`]) and what belongs to none: how far each is, and how much there is
//! to do. A click makes one the current one, a double click shows its files, and a new one can be made.

use super::look::{Colors, Look};
use super::{PALE, Visit};
use crate::badge::Badge;
use crate::current::{current, start_project, take_up};
use crate::dates::weekday_and_day;
use crate::editor::parts::{Choice, Symbol};
use crate::keeper::keeper;
use crate::model::{Board, Office, Paging, Project, Status, Title};
use crate::wording::{length_text, status_name};
use filemar_i18n::{t, tf, tn};
use filemar_ui_base::color::{RgbaExt as _, hex};
use filemar_view::view_host::ViewHost;
use gpui::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Div, Entity, EventEmitter, FocusHandle, FontWeight,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Render, ScrollHandle,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, px,
};
use gpui_text_input::{InputEvent, TextInput};

/// The field for the name of a new project.
struct NameField {
    input: Entity<TextInput>,
    _written: Subscription,
}

pub(super) struct Projects {
    host: &'static dyn ViewHost,
    /// The computer's focus: what takes the keys while no name is written.
    focus: FocusHandle,
    look: Look,
    /// Where the keys are; `None`: on the current one.
    marked: Option<Board>,
    naming: Option<NameField>,
    scroll: ScrollHandle,
}

/// Where the user wants to go from here.
impl EventEmitter<Visit> for Projects {}

/// What the page lists, in its order.
fn boards(office: &Office) -> Vec<Board> {
    let projects = office.projects_by_rank().into_iter().map(|project| Board::Project(project.id()));
    projects.chain([Board::General]).collect()
}

/// What is said about a project beside its name; what there is nothing of is left out.
#[derive(Default)]
struct Facts {
    status: String,
    due: String,
    tasks: String,
    files: String,
    time: String,
}

impl Facts {
    fn of(project: Option<&Project>, office: &Office) -> Facts {
        let id = project.map(Project::id);
        let open = office.tasks().filter(|task| task.project() == id && !task.status().is_done()).count();
        let tasks = if open > 0 { tn!("office.pc_open_tasks", open) } else { String::new() };
        let Some(project) = project else { return Facts { tasks, ..Facts::default() } };
        let (files, worked) = (project.files.iter().len(), project.times.total());
        Facts {
            status: if project.status == Status::None { String::new() } else { status_name(project.status).to_owned() },
            due: project.due.map(|due| tf!("office.due_on", weekday_and_day(due))).unwrap_or_default(),
            tasks,
            files: if files > 0 { tn!("office.pc_file_count", files) } else { String::new() },
            time: if worked.is_zero() { String::new() } else { length_text(worked) },
        }
    }

    /// The columns with their widths in pixels.
    fn columns(self) -> [(String, f32); 5] {
        [(self.status, 92.0), (self.due, 112.0), (self.tasks, 134.0), (self.files, 88.0), (self.time, 74.0)]
    }
}

impl Projects {
    pub(super) fn new(host: &'static dyn ViewHost, focus: FocusHandle) -> Projects {
        Projects { host, focus, look: Look::Light, marked: None, naming: None, scroll: ScrollHandle::new() }
    }

    pub(super) fn set_look(&mut self, look: Look, cx: &mut Context<Self>) {
        self.look = look;
        cx.notify();
    }

    fn choose(&mut self, board: Board, cx: &mut Context<Self>) {
        self.marked = None;
        take_up(board, cx);
        cx.notify();
    }

    fn click(&mut self, board: Board, event: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        const DOUBLE: usize = 2;
        window.focus(&self.focus, cx);
        self.choose(board, cx);
        if event.click_count() == DOUBLE {
            cx.emit(Visit::Files);
        }
    }

    /// A key that no field took; returns whether it did something.
    pub(super) fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match event.keystroke.key.as_str() {
            "down" => self.step(Paging::On, cx),
            "up" => self.step(Paging::Back, cx),
            "enter" => {
                self.choose(self.marked(cx), cx);
                cx.emit(Visit::Files);
            }
            "insert" => self.ask_name(window, cx),
            _ => return false,
        }
        true
    }

    /// What the keys are on.
    fn marked(&self, cx: &App) -> Board {
        let office = keeper(cx).office(cx);
        self.marked.filter(|marked| boards(office).contains(marked)).unwrap_or_else(|| current(cx))
    }

    fn step(&mut self, paging: Paging, cx: &mut Context<Self>) {
        let boards = boards(keeper(cx).office(cx));
        let marked = self.marked(cx);
        let at = boards.iter().position(|board| *board == marked).unwrap_or(0);
        let to = match paging {
            Paging::Back => at.saturating_sub(1),
            Paging::On => (at + 1).min(boards.len() - 1),
        };
        self.marked = Some(boards[to]);
        self.scroll.scroll_to_item(to);
        cx.notify();
    }

    fn ask_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| TextInput::new(window, cx).with_placeholder(t("office.project_name_hint")));
        let written =
            cx.subscribe_in(&input, window, |this: &mut Self, _, event: &InputEvent, window, cx| match event {
                InputEvent::Submit => this.make(window, cx),
                InputEvent::Cancel => this.end_naming(window, cx),
                InputEvent::Changed
                | InputEvent::Blur
                | InputEvent::Key(_)
                | InputEvent::BackTab
                | InputEvent::Paste => {}
            });
        // Focused after it was laid out: a field that is not there loses the focus at once.
        let field = input.clone();
        window.defer(cx, move |window, cx| TextInput::focus(&field, window, cx));
        self.naming = Some(NameField { input, _written: written });
        cx.notify();
    }

    /// Makes the project that was named. Without a name the field stays open.
    fn make(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.naming.as_ref().and_then(|naming| Title::parse(naming.input.read(cx).text()));
        let Some(name) = name else { return };
        let (project, _) = start_project(name, cx);
        self.marked = None;
        self.end_naming(window, cx);
        let at = boards(keeper(cx).office(cx)).iter().position(|board| *board == Board::Project(project));
        if let Some(at) = at {
            self.scroll.scroll_to_item(at);
        }
    }

    fn end_naming(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.naming = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// The button for a new project, or the field for its name.
    fn head(&self, cx: &mut Context<Self>) -> Div {
        const BUTTON: f32 = 25.0;
        let colors = self.look.colors();
        let inks = colors.inks;
        let head = div().flex().flex_none().items_center().gap(px(6.0)).h(px(36.0)).px(px(8.0));
        let head = head.border_b_1().border_color(colors.line);
        let Some(naming) = &self.naming else {
            let ask = cx.listener(|this: &mut Self, _, window, cx| this.ask_name(window, cx));
            let label = format!("+ {}", t("office.new_project"));
            return head.child(inks.text_button("new-project", None, label, Choice::Chosen, ask).h(px(BUTTON)));
        };
        let make = cx.listener(|this: &mut Self, _, window, cx| this.make(window, cx));
        let cancel = cx.listener(|this: &mut Self, _, window, cx| this.end_naming(window, cx));
        let field = div()
            .w(px(320.0))
            .h(px(BUTTON))
            .px(px(5.0))
            // White in the dark too: the field's caret is made for the program's own colors.
            .bg(hex(0xFFFFFF))
            .text_color(hex(0x23262B))
            .border_1()
            .border_color(PALE)
            .child(naming.input.clone());
        head.child(field)
            .child(inks.text_button("make", None, t("office.pc_make"), Choice::Chosen, make).h(px(BUTTON)))
            .child(inks.text_button("cancel", None, t("office.pc_cancel"), Choice::Open, cancel).h(px(BUTTON)))
    }

    fn row(&self, index: usize, board: Board, colors: &'static Colors, cx: &mut Context<Self>) -> AnyElement {
        const HEIGHT: f32 = 34.0;
        const STRIP: f32 = 7.0;
        let office = keeper(cx).office(cx);
        let project = board.project().and_then(|id| office.project(id));
        let badge = Badge::of(project, &self.host.prefs(cx).tags);
        let facts = Facts::of(project, office);
        let is_done = project.is_some_and(|project| project.status.is_done());
        let is_current = board == current(cx);
        let (ink, soft) = match (is_current, is_done) {
            (true, _) => (badge.color.text_on(), badge.color.text_on()),
            (false, true) => (colors.inks.soft, colors.inks.soft),
            (false, false) => (colors.inks.ink, colors.inks.soft),
        };
        let is_marked = self.marked.is_some() && self.marked(cx) == board;
        let click = cx.listener(move |this: &mut Self, event: &ClickEvent, window, cx| {
            this.click(board, event, window, cx);
        });
        let row = div()
            .id(("project", index))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .h(px(HEIGHT))
            .pr(px(10.0))
            .rounded(px(4.0))
            .overflow_hidden()
            .cursor_pointer()
            .border_2()
            .border_color(if is_marked { colors.inks.ink } else { gpui::transparent_black().into() })
            .text_color(ink)
            .on_click(click);
        let row = if is_current { row.bg(badge.color) } else { row.hover(|style| style.bg(colors.row_hover)) };
        let columns = facts.columns().map(|(text, width)| {
            div().flex_none().w(px(width)).truncate().text_size(px(12.0)).text_color(soft).child(text)
        });
        row.child(div().flex_none().w(px(STRIP)).h_full().bg(badge.color))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(div().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).child(badge.name))
                    .children(badge.favorite.then(|| Symbol::Favorite.element(ink))),
            )
            .children(columns)
            .into_any_element()
    }
}

impl Render for Projects {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = self.look.colors();
        let boards = boards(keeper(cx).office(cx));
        let rows: Vec<AnyElement> =
            boards.into_iter().enumerate().map(|(index, board)| self.row(index, board, colors, cx)).collect();
        let list = div()
            .id("projects")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .flex()
            .flex_col()
            .gap(px(2.0))
            .p(px(6.0))
            .children(rows);
        div().size_full().flex().flex_col().child(self.head(cx)).child(list)
    }
}

//! The office's settings on the computer: the same as on the program's settings page, and the hours of each weekday.

use crate::dates::weekday_name;
use crate::editor::parts::{Choice as Chosen, button, text_button};
use crate::model::{ClockTime, FreeDays, Stretch, WorkDay, WorkEnd, WorkingHours};
use crate::prefs::{OfficePrefs, PREFS, Sounds};
use crate::scout::home;
use crate::wording::stretch_name;
use chrono::Weekday;
use filemar_fs::path::LocalPath;
use filemar_i18n::{Choice, t, tf};
use filemar_view::view_host::ViewHost;
use gpui::{
    AnyElement, App, Div, ElementId, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    PathPromptOptions, StatefulInteractiveElement as _, Styled as _, div, px,
};

/// How many minutes a click moves an end of the working time.
const STEP: u16 = 30;
const NAME_WIDTH: f32 = 130.0;

fn change(host: &'static dyn ViewHost, cx: &mut App, mut f: impl FnMut(&mut OfficePrefs)) {
    host.change_views(cx, &mut |sections| PREFS.change(sections, &mut f));
    cx.refresh_windows();
}

fn heading(text: &'static str) -> Div {
    div().pt(px(8.0)).font_weight(FontWeight::SEMIBOLD).child(text)
}

fn row(name: &'static str) -> Div {
    div().flex().items_center().gap(px(6.0)).child(div().w(px(NAME_WIDTH)).flex_none().child(name))
}

/// The page with all of them.
pub(super) fn page(host: &'static dyn ViewHost, cx: &App) -> impl IntoElement + use<> {
    let prefs = PREFS.get(host.view_sections(cx));
    let hours = &prefs.hours;
    let days = hours.week_of_weekdays().map(|weekday| weekday_row(host, weekday, hours));
    let starts = choices("week-start", hours.week_start(), move |start, cx| {
        change(host, cx, |prefs| prefs.hours.set_week_start(start));
    });
    let regions = choices("holidays", hours.region(), move |region, cx| {
        change(host, cx, |prefs| prefs.hours.set_region(region));
    });
    let shown = prefs.free_days == FreeDays::Shown;
    let free_days = text_button("free-days", None, yes_or_no(shown), Chosen::of(shown), move |_, _, cx| {
        change(host, cx, |prefs| prefs.free_days = prefs.free_days.switched());
    });
    let rows = div()
        .flex()
        .flex_col()
        .gap(px(3.0))
        .px(px(16.0))
        .pb(px(12.0))
        .child(heading(t("office.pc_working_time")))
        .children(days)
        .child(heading(t("office.pc_timer")))
        .children(timer_rows(host, &prefs))
        .child(heading(t("office.pc_suggestions")))
        .children(search_rows(host, &prefs, cx))
        .child(heading(t("office.pc_calendar")))
        .child(row(t("office.show_free_days")).child(free_days))
        .child(div().pt(px(4.0)).child(t("office.week_start")))
        .child(starts)
        .child(div().pt(px(4.0)).child(t("office.holidays")))
        .child(regions);
    // Not a column itself: that would squeeze the rows instead of scrolling them.
    div().id("office-settings").size_full().overflow_y_scroll().child(rows)
}

/// The lengths of work and breaks, the rounds up to the long break, the sounds and the reminder to drink.
fn timer_rows(host: &'static dyn ViewHost, prefs: &OfficePrefs) -> Vec<Div> {
    let rhythm = prefs.rhythm;
    let lengths = Stretch::ALL.into_iter().enumerate().map(|(index, stretch)| {
        let minutes = tf!("office.minutes", rhythm.length(stretch).minutes());
        let step = move |by: i8, cx: &mut App| {
            change(host, cx, |prefs| {
                let length = prefs.rhythm.length(stretch).plus(by);
                prefs.rhythm.set_length(stretch, length);
            });
        };
        row(stretch_name(stretch)).child(stepper(("stretch", index).into(), minutes, step))
    });
    let step = move |by: i8, cx: &mut App| {
        change(host, cx, |prefs| prefs.rhythm.rounds = prefs.rhythm.rounds.plus(by));
    };
    let rounds = row(t("office.rounds")).child(stepper("rounds".into(), rhythm.rounds.count().to_string(), step));
    let heard = prefs.sounds == Sounds::On;
    let sounds = text_button("sounds", None, yes_or_no(heard), Chosen::of(heard), move |_, _, cx| {
        change(host, cx, |prefs| prefs.sounds = prefs.sounds.switched());
    });
    let drinking = choices("drinking", prefs.drinking, move |drinking, cx| {
        change(host, cx, |prefs| prefs.drinking = drinking);
    });
    let others = [rounds, row(t("office.sounds")).child(sounds), row(t("office.drinking")).child(drinking)];
    lengths.chain(others).collect()
}

/// How often filemar looks for what it could suggest, and the folders it looks through.
fn search_rows(host: &'static dyn ViewHost, prefs: &OfficePrefs, cx: &App) -> Vec<Div> {
    let case = host.path_case();
    let interval = choices("search-interval", prefs.search_interval, move |interval, cx| {
        change(host, cx, |prefs| prefs.search_interval = interval);
    });
    let places = prefs.search_places.folders(home(host, cx).as_ref()).into_iter().enumerate().map(|(index, folder)| {
        let name = folder.as_path().display().to_string();
        let remove =
            text_button(("search-less", index), None, t("office.search_remove"), Chosen::Open, move |_, _, cx| {
                let home = home(host, cx);
                change(host, cx, |prefs| prefs.search_places.remove(&folder, home.as_ref(), case));
            });
        div().flex().items_center().gap(px(6.0)).child(div().min_w_0().truncate().child(name)).child(remove)
    });
    let add =
        text_button("search-more", None, t("office.search_add"), Chosen::Open, move |_, _, cx| add_place(host, cx));
    let mut rows = vec![row(t("office.search_interval")).child(interval), div().child(t("office.search_places"))];
    rows.extend(places);
    rows.push(div().flex().child(add));
    rows
}

/// Lets the user choose a folder filemar looks through.
fn add_place(host: &'static dyn ViewHost, cx: &mut App) {
    let prompt = Some(t("ops.choose_folder").into());
    let chosen = cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt });
    cx.spawn(async move |cx| {
        let Ok(Ok(Some(folders))) = chosen.await else { return };
        cx.update(|cx| {
            let home = home(host, cx);
            for folder in folders {
                let folder = LocalPath::from_system(folder);
                change(host, cx, |prefs| prefs.search_places.add(folder.clone(), home.as_ref(), host.path_case()));
            }
        });
    })
    .detach();
}

/// A value between buttons for one less and one more.
fn stepper(id: ElementId, value: String, step: impl Fn(i8, &mut App) + Copy + 'static) -> Div {
    let button = |name: &'static str, text: &'static str, by: i8| {
        let id = ElementId::NamedChild(std::sync::Arc::new(id.clone()), name.into());
        button(id, Chosen::Open, move |_, _, cx| step(by, cx)).size(px(26.0)).text_size(px(17.0)).child(text)
    };
    div()
        .flex()
        .items_center()
        .child(button("less", "−", -1))
        .child(div().w(px(64.0)).flex().justify_center().child(value))
        .child(button("more", "+", 1))
}

fn yes_or_no(yes: bool) -> &'static str {
    if yes { t("office.pc_yes") } else { t("office.pc_no") }
}

/// Every value of `T` to choose from.
fn choices<T: Choice + PartialEq>(id: &'static str, value: T, set: impl Fn(T, &mut App) + Copy + 'static) -> Div {
    let options = T::ALL.iter().enumerate().map(move |(index, &option)| {
        let choice = Chosen::of(option == value);
        text_button((id, index), None, t(option.label()), choice, move |_, _, cx| set(option, cx))
    });
    div().flex().flex_wrap().gap(px(2.0)).children(options)
}

fn weekday_row(host: &'static dyn ViewHost, weekday: Weekday, hours: &WorkingHours) -> Div {
    let day = hours.weekday(weekday);
    let works = hours.is_work_weekday(weekday);
    let index = weekday.num_days_from_monday() as usize;
    let switch = text_button(("works", index), None, yes_or_no(works), Chosen::of(works), move |_, _, cx| {
        change(host, cx, |prefs| prefs.hours.switch_weekday(weekday));
    });
    let ends: Vec<AnyElement> = match day {
        WorkDay::Free => Vec::new(),
        WorkDay::Working(slot) => [(WorkEnd::Start, "start"), (WorkEnd::Stop, "stop")]
            .into_iter()
            .map(|(end, id)| end_stepper(host, weekday, end, end.minutes(slot), (id, index).into()).into_any_element())
            .collect(),
    };
    row(weekday_name(weekday)).child(div().w(px(56.0)).flex_none().flex().child(switch)).children(ends)
}

/// The time of one end of the working time between buttons to move it.
fn end_stepper(host: &'static dyn ViewHost, weekday: Weekday, end: WorkEnd, minutes: u16, id: ElementId) -> Div {
    let move_to = move |to: Option<u16>, cx: &mut App| {
        if let Some(to) = to {
            change(host, cx, |prefs| prefs.hours.move_end(weekday, end, to));
        }
    };
    let step = |name: &'static str, text: &'static str, to: Option<u16>| {
        button(ElementId::NamedChild(std::sync::Arc::new(id.clone()), name.into()), Chosen::Open, move |_, _, cx| {
            move_to(to, cx);
        })
        .size(px(26.0))
        .text_size(px(17.0))
        .child(text)
    };
    div()
        .flex()
        .items_center()
        .pl(px(10.0))
        .child(step("less", "−", minutes.checked_sub(STEP)))
        .child(div().w(px(52.0)).flex().justify_center().child(ClockTime::end_text(minutes)))
        .child(step("more", "+", minutes.checked_add(STEP)))
}

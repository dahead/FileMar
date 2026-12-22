//! What goes on in the office by the clock, also while nobody looks at it ([`Clockwork`]): the timer runs and rings,
//! the radio calls the user for reminders, and filemar looks for what it could suggest. One for all windows; the app starts it once ([`start`]), tells it of changed
//! settings ([`set_up`]) and lets it end before the office is saved ([`finish`]). A call is seen on the radio, heard,
//! and told in the status bar while the office is not to be seen.

use crate::dates::{long_day, today};
use crate::keeper::keeper;
use crate::model::{Call, CoffeeCup, Office, Pomodoro, ProjectId, Purpose, Stretch, TimerLength, WaterGlass, Worked};
use crate::prefs::{OfficePrefs, PREFS};
use crate::wording::stretch_over;
use filemar_audio::sound::Sound;
use filemar_core::view_sections::ViewSections;
use filemar_fs::day::Day;
use filemar_fs::time::Timestamp;
use filemar_i18n::{t, tf};
use filemar_ui_base::notice::{self, Notice};
use filemar_view::view_host::ViewHost;
use gpui::{App, Global, Task};
use std::time::{Duration, Instant};

/// The longest time between two looks at what is due: reminders are set to the minute, and the user may change them.
const LONGEST_REST: Duration = Duration::from_secs(20);

/// A call the user did not answer yet.
#[derive(Clone, Copy, Debug)]
struct Calling {
    call: Call,
    since: Instant,
}

pub(crate) struct Clockwork {
    host: &'static dyn ViewHost,
    timer: Pomodoro,
    /// The first one is on the radio.
    calls: Vec<Calling>,
    /// Up to when reminders were looked for; `None` before the office was read.
    looked: Option<Timestamp>,
    /// The office's version that was last looked at.
    version: u64,
    /// Whether the user was asked if they still work since the timer last ran.
    asked: bool,
    water: WaterGlass,
    coffee: CoffeeCup,
    /// When the office was last seen on a screen.
    seen: Option<Instant>,
    /// Looks at what is due; another one takes its place when the timer changes.
    _looks: Task<()>,
}

impl Global for Clockwork {}

/// Lets the time in the office run.
pub fn start(host: &'static dyn ViewHost, cx: &mut App) {
    let prefs = PREFS.get(host.view_sections(cx));
    cx.set_global(Clockwork {
        host,
        timer: Pomodoro::new(prefs.rhythm, prefs.purpose),
        calls: Vec::new(),
        looked: None,
        version: 0,
        asked: false,
        water: WaterGlass::full(Instant::now()),
        coffee: CoffeeCup::fresh(Instant::now()),
        seen: None,
        _looks: looks(cx),
    });
}

/// The settings changed.
pub fn set_up(views: &ViewSections, cx: &mut App) {
    let rhythm = PREFS.get(views).rhythm;
    cx.global_mut::<Clockwork>().timer.set_rhythm(rhythm);
}

/// The program ends: what was worked until now is written down.
pub fn finish(cx: &mut App) {
    let worked = cx.global_mut::<Clockwork>().timer.interrupt(Instant::now());
    write_down(worked, cx);
}

/// Looks at what is due again and again.
fn looks(cx: &App) -> Task<()> {
    cx.spawn(async move |cx| {
        loop {
            let rest = cx.update(look);
            cx.background_executor().timer(rest).await;
        }
    })
}

/// Does what is due and returns how long nothing else will be.
fn look(cx: &mut App) -> Duration {
    follow_office(cx);
    let now = Instant::now();
    if let Some((ended, worked)) = cx.global_mut::<Clockwork>().timer.ring(now) {
        write_down(worked, cx);
        call(Call::Rang(ended), cx);
    }
    let worked = cx.global_mut::<Clockwork>().timer.save(now);
    write_down(worked, cx);
    let clockwork = cx.global_mut::<Clockwork>();
    if clockwork.timer.wonders(now) && !std::mem::replace(&mut clockwork.asked, true) {
        call(Call::StillWorking, cx);
    }
    look_for_reminders(cx);
    let clockwork = cx.global::<Clockwork>();
    crate::scout::look_again(clockwork.host, clockwork.seen.is_some(), cx);
    let rings_in = cx.global::<Clockwork>().timer.rings_at().map(|at| at.saturating_duration_since(Instant::now()));
    rings_in.map_or(LONGEST_REST, |wait| wait.min(LONGEST_REST))
}

fn look_for_reminders(cx: &mut App) {
    // The office is read a moment after the start, which gives it its first version.
    if keeper(cx).version(cx) == 0 {
        return;
    }
    let now = Timestamp::now();
    let looked = cx.global_mut::<Clockwork>().looked.replace(now);
    let prefs = prefs(cx);
    let office = keeper(cx).office(cx);
    let calls = match looked {
        Some(looked) => office.calls_between(looked, now, &prefs.hours),
        None => office.missed_calls(now, &prefs.hours),
    };
    for due in calls {
        call(due, cx);
    }
}

fn prefs(cx: &App) -> std::sync::Arc<OfficePrefs> {
    PREFS.get(cx.global::<Clockwork>().host.view_sections(cx))
}

/// Lets something in the office be heard, unless the user switched its sounds off.
pub(crate) fn play(sound: Sound, cx: &App) {
    prefs(cx).sounds.play(sound);
}

/// Calls the user.
fn call(call: Call, cx: &mut App) {
    /// The office is painted at least once in this time while it is to be seen.
    const SEEN: Duration = Duration::from_secs(65);
    let clockwork = cx.global_mut::<Clockwork>();
    if clockwork.calls.iter().any(|calling| calling.call == call) {
        return;
    }
    clockwork.calls.push(Calling { call, since: Instant::now() });
    let is_seen = clockwork.seen.is_some_and(|seen| seen.elapsed() < SEEN);
    let sound = match call {
        Call::Rang(_) => Some(Sound::KitchenBell),
        Call::Reminder(_) | Call::TaskIsBack(_) | Call::ProjectIsBack(_) => Some(Sound::Alarm),
        // It must not disturb those who left.
        Call::StillWorking => None,
    };
    if let Some(sound) = sound {
        play(sound, cx);
        if !is_seen {
            notice::post(Notice::info(text(call, keeper(cx).office(cx))));
        }
    }
    cx.refresh_windows();
}

/// What the radio says for a call.
fn text(call: Call, office: &Office) -> String {
    let task = |id| {
        let title = office.task(id).and_then(|task| task.title.as_ref());
        title.map_or_else(|| t("office.untitled").to_owned(), ToString::to_string)
    };
    match call {
        Call::Reminder(id) => {
            let slot = office.task(id).and_then(|task| task.schedule.appointment());
            match slot.and_then(|appointment| Some((appointment.day(), appointment.slot?.start()))) {
                Some((day, start)) if day == today() => format!("{start} {}", task(id)),
                Some((day, _)) => format!("{}: {}", long_day(day), task(id)),
                None => task(id),
            }
        }
        Call::TaskIsBack(id) => tf!("office.is_back", task(id)),
        Call::ProjectIsBack(id) => {
            tf!("office.is_back", office.project(id).map(|project| project.name.to_string()).unwrap_or_default())
        }
        Call::Rang(stretch) => stretch_over(stretch).to_owned(),
        Call::StillWorking => t("office.still_working").to_owned(),
    }
}

/// The call on the radio.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Announcement {
    pub(crate) text: String,
    /// How long the radio has called.
    pub(crate) age: Duration,
}

pub(crate) fn announcement(cx: &App) -> Option<Announcement> {
    let calling = cx.global::<Clockwork>().calls.first()?;
    Some(Announcement { text: text(calling.call, keeper(cx).office(cx)), age: calling.since.elapsed() })
}

/// The user heard the call on the radio. Who does not work any more begins anew the next time.
pub(crate) fn silence(cx: &mut App) {
    let clockwork = cx.global_mut::<Clockwork>();
    if clockwork.calls.is_empty() {
        return;
    }
    match clockwork.calls.remove(0).call {
        Call::StillWorking => clockwork.timer.end_rounds(),
        Call::Reminder(_) | Call::TaskIsBack(_) | Call::ProjectIsBack(_) | Call::Rang(_) => {}
    }
    cx.refresh_windows();
}

/// The office is on a screen.
pub(crate) fn is_seen(cx: &mut App) {
    cx.global_mut::<Clockwork>().seen = Some(Instant::now());
}

/// The office may have changed: calls about what is gone or done end, and the timer stops for a project put aside.
pub(crate) fn follow_office(cx: &mut App) {
    let keeper = keeper(cx);
    let version = keeper.version(cx);
    if std::mem::replace(&mut cx.global_mut::<Clockwork>().version, version) == version {
        return;
    }
    let calls = std::mem::take(&mut cx.global_mut::<Clockwork>().calls);
    let office = keeper.office(cx);
    let open = calls.into_iter().filter(|calling| calling.call.is_open(office)).collect();
    let project = timer(cx).purpose().project();
    let (is_gone, is_paused) = match project.map(|id| office.project(id)) {
        Some(None) => (true, false),
        Some(Some(project)) => (false, project.status.is_paused()),
        None => (false, false),
    };
    cx.global_mut::<Clockwork>().calls = open;
    if is_gone {
        serve(Purpose::Breaks, cx);
    } else if is_paused && timer(cx).is_running() && timer(cx).stretch() == Stretch::Work {
        use_timer(cx, |timer, now, _| timer.interrupt(now));
    }
}

pub(crate) fn timer(cx: &App) -> &Pomodoro {
    &cx.global::<Clockwork>().timer
}

pub(crate) fn water(cx: &App) -> &WaterGlass {
    &cx.global::<Clockwork>().water
}

/// Takes a sip of the water, or fills the empty glass.
pub(crate) fn drink(cx: &mut App) {
    cx.global_mut::<Clockwork>().water.drink(Instant::now());
    cx.refresh_windows();
}

pub(crate) fn coffee(cx: &App) -> &CoffeeCup {
    &cx.global::<Clockwork>().coffee
}

/// Takes a sip of the coffee, or pours a fresh one into the empty cup.
pub(crate) fn sip_coffee(cx: &mut App) {
    cx.global_mut::<Clockwork>().coffee.drink(Instant::now());
    cx.refresh_windows();
}

/// When the user should drink again.
pub(crate) fn thirsty_at(cx: &App) -> Option<Instant> {
    water(cx).reminds_at(prefs(cx).drinking)
}

/// For how long the user should have drunk; `None` while they need not.
pub(crate) fn thirst(cx: &App) -> Option<Duration> {
    Instant::now().checked_duration_since(thirsty_at(cx)?)
}

fn write_down(worked: Option<Worked>, cx: &mut App) {
    if let Some(worked) = worked {
        keeper(cx).write_down(worked, cx);
    }
}

/// The user does something with the timer: that answers what it called for, and its times and purpose are remembered.
fn use_timer(cx: &mut App, f: impl FnOnce(&mut Pomodoro, Instant, Day) -> Option<Worked>) {
    let looks = looks(cx);
    let clockwork = cx.global_mut::<Clockwork>();
    let worked = f(&mut clockwork.timer, Instant::now(), today());
    clockwork.calls.retain(|calling| !calling.call.is_from_timer());
    clockwork.asked = false;
    clockwork._looks = looks;
    let (host, rhythm, purpose) = (clockwork.host, *clockwork.timer.rhythm(), clockwork.timer.purpose());
    write_down(worked, cx);
    host.change_views(cx, &mut |views| PREFS.change(views, |p| (p.rhythm, p.purpose) = (rhythm, purpose)));
    cx.refresh_windows();
}

/// Starts the timer, interrupts it or lets it go on.
pub(crate) fn press_timer(cx: &mut App) {
    play(Sound::Click, cx);
    use_timer(cx, Pomodoro::press);
}

pub(crate) fn turn_timer(length: TimerLength, cx: &mut App) {
    use_timer(cx, |timer, now, _| timer.turn_to(length, now));
}

pub(crate) fn choose(stretch: Stretch, cx: &mut App) {
    use_timer(cx, |timer, now, _| timer.choose(stretch, now));
}

pub(crate) fn serve(purpose: Purpose, cx: &mut App) {
    use_timer(cx, |timer, now, today| timer.serve(purpose, now, today));
}

/// Starts work on a project.
pub(crate) fn start_for(project: ProjectId, cx: &mut App) {
    play(Sound::Click, cx);
    use_timer(cx, |timer, now, today| timer.start_for(Purpose::Project(project), now, today));
}

/// The project `from` becomes a part of `into`: the timer goes on for that.
pub(crate) fn merges(from: ProjectId, into: ProjectId, cx: &mut App) {
    if timer(cx).purpose() == Purpose::Project(from) {
        serve(Purpose::Project(into), cx);
    }
}

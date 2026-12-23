//! The kitchen timer on the desk ([`Pomodoro`]): it runs through stretches of work and breaks ([`Stretch`]) as long as
//! its [`Rhythm`] says, always to a set end, and says how much time was worked on a project ([`Worked`]). What time it
//! is comes from the caller. The time stands still while the computer sleeps, as far as the system's clock does.

use super::project::ProjectId;
use super::time_sheet::TimeEntryId;
use filemar_fs::day::Day;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::time::{Duration, Instant};

const MINUTE: Duration = Duration::from_secs(60);

/// A time the timer can be set to: 1 to 60 whole minutes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct TimerLength(u8);

/// The timer's scale does not have this number of minutes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotOnScale(u8);

impl fmt::Display for NotOnScale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the timer cannot be set to {} minutes", self.0)
    }
}

impl std::error::Error for NotOnScale {}

impl TryFrom<u8> for TimerLength {
    type Error = NotOnScale;

    fn try_from(minutes: u8) -> Result<TimerLength, NotOnScale> {
        if (1..=Self::LONGEST).contains(&minutes) { Ok(TimerLength(minutes)) } else { Err(NotOnScale(minutes)) }
    }
}

impl From<TimerLength> for u8 {
    fn from(length: TimerLength) -> u8 {
        length.0
    }
}

impl TimerLength {
    /// The minutes once around the scale.
    pub const LONGEST: u8 = 60;

    /// Every time on the scale, the shortest first.
    pub fn all() -> impl Iterator<Item = TimerLength> {
        (1..=Self::LONGEST).map(TimerLength)
    }

    /// The time on the scale closest to `minutes`.
    pub fn nearest(minutes: f32) -> TimerLength {
        TimerLength(minutes.round().clamp(1.0, f32::from(Self::LONGEST)) as u8)
    }

    /// The time `minutes` longer or, below 0, shorter, as far as the scale goes.
    #[must_use]
    pub fn plus(self, minutes: i8) -> TimerLength {
        TimerLength(self.0.saturating_add_signed(minutes).clamp(1, Self::LONGEST))
    }

    pub fn minutes(self) -> u8 {
        self.0
    }

    pub fn duration(self) -> Duration {
        MINUTE * u32::from(self.0)
    }
}

/// What the timer runs for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stretch {
    Work,
    ShortBreak,
    LongBreak,
}

impl Stretch {
    pub const ALL: [Stretch; 3] = [Stretch::Work, Stretch::ShortBreak, Stretch::LongBreak];
}

/// How many stretches of work come before the long break: 1 to 12.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "u8", into = "u8")]
pub struct Rounds(u8);

impl Rounds {
    const MOST: u8 = 12;

    pub fn count(self) -> u8 {
        self.0
    }

    /// Every number of rounds there can be, the smallest first.
    pub fn all() -> impl Iterator<Item = Rounds> {
        (1..=Self::MOST).map(Rounds)
    }
}

impl From<u8> for Rounds {
    /// The closest number of rounds there can be.
    fn from(rounds: u8) -> Rounds {
        Rounds(rounds.clamp(1, Self::MOST))
    }
}

impl From<Rounds> for u8 {
    fn from(rounds: Rounds) -> u8 {
        rounds.0
    }
}

/// How long the stretches are and when the long break comes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rhythm {
    work: TimerLength,
    short_break: TimerLength,
    long_break: TimerLength,
    pub rounds: Rounds,
}

impl Default for Rhythm {
    /// As the Pomodoro technique has it.
    fn default() -> Rhythm {
        Rhythm { work: TimerLength(25), short_break: TimerLength(5), long_break: TimerLength(15), rounds: Rounds(4) }
    }
}

impl Rhythm {
    pub fn length(&self, stretch: Stretch) -> TimerLength {
        match stretch {
            Stretch::Work => self.work,
            Stretch::ShortBreak => self.short_break,
            Stretch::LongBreak => self.long_break,
        }
    }

    pub fn set_length(&mut self, stretch: Stretch, length: TimerLength) {
        *match stretch {
            Stretch::Work => &mut self.work,
            Stretch::ShortBreak => &mut self.short_break,
            Stretch::LongBreak => &mut self.long_break,
        } = length;
    }
}

/// What the time of work is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Purpose {
    /// Nothing that is written down: the timer only reminds of breaks.
    #[default]
    Breaks,
    /// It goes to the time sheet of a project.
    Project(ProjectId),
}

impl Purpose {
    pub fn project(self) -> Option<ProjectId> {
        match self {
            Purpose::Breaks => None,
            Purpose::Project(id) => Some(id),
        }
    }
}

/// Time worked on a project that no time sheet has yet.
#[must_use = "it has to go to the project's time sheet"]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Worked {
    pub(super) project: ProjectId,
    /// The entry of the stretch of work it belongs to, which may be on the sheet already.
    pub(super) entry: TimeEntryId,
    pub(super) day: Day,
    pub(super) time: Duration,
}

/// The entry on the time sheet that a stretch of work fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Line {
    entry: TimeEntryId,
    day: Day,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hand {
    /// Set to the full length of the stretch.
    Set,
    /// Runs since an instant, with this much left then.
    Running { since: Instant, left: Duration },
    /// The user interrupted it.
    Held { left: Duration },
}

/// Whether the timer waits for the user in the middle of the rounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Waiting {
    No,
    Since(Instant),
    /// It has waited so long that it asks whether they still work.
    Asks,
}

/// The timer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pomodoro {
    rhythm: Rhythm,
    purpose: Purpose,
    stretch: Stretch,
    /// The stretches of work done since the last long break.
    worked: u8,
    hand: Hand,
    line: Option<Line>,
    waiting: Waiting,
    /// The stretch at whose end it rang, until the user does something with it.
    rang: Option<Stretch>,
}

impl Pomodoro {
    /// After waiting this long the user is asked whether they still work.
    const PATIENCE: Duration = Duration::from_secs(30 * 60);

    pub fn new(rhythm: Rhythm, purpose: Purpose) -> Pomodoro {
        Pomodoro {
            rhythm,
            purpose,
            stretch: Stretch::Work,
            worked: 0,
            hand: Hand::Set,
            line: None,
            waiting: Waiting::No,
            rang: None,
        }
    }

    /// Other lengths count from the next stretch on.
    pub fn set_rhythm(&mut self, rhythm: Rhythm) {
        self.rhythm = rhythm;
    }

    pub fn rhythm(&self) -> &Rhythm {
        &self.rhythm
    }

    pub fn purpose(&self) -> Purpose {
        self.purpose
    }

    pub fn stretch(&self) -> Stretch {
        self.stretch
    }

    /// The stretches of work done since the last long break.
    pub fn rounds_worked(&self) -> u8 {
        self.worked
    }

    pub fn is_running(&self) -> bool {
        matches!(self.hand, Hand::Running { .. })
    }

    /// Whether the user interrupted it.
    pub fn is_held(&self) -> bool {
        matches!(self.hand, Hand::Held { .. })
    }

    /// The time it shows.
    pub fn left(&self, now: Instant) -> Duration {
        match self.hand {
            Hand::Set => self.rhythm.length(self.stretch).duration(),
            Hand::Running { since, left } => left.saturating_sub(now.saturating_duration_since(since)),
            Hand::Held { left } => left,
        }
    }

    /// The project time runs for at the moment, and how much of it is not on the time sheet yet.
    pub fn unwritten(&self, now: Instant) -> Option<(ProjectId, Duration)> {
        let Hand::Running { left, .. } = self.hand else { return None };
        let project = self.purpose.project().filter(|_| self.stretch == Stretch::Work)?;
        Some((project, left - self.left(now)))
    }

    /// Stops the hand where it is; returns what was worked since it last started.
    fn hold(&mut self, now: Instant) -> Option<Worked> {
        let Hand::Running { .. } = self.hand else { return None };
        let unwritten = self.unwritten(now);
        self.hand = Hand::Held { left: self.left(now) };
        self.waiting = Waiting::Since(now);
        let ((project, time), line) = (unwritten?, self.line?);
        Some(Worked { project, entry: line.entry, day: line.day, time })
    }

    /// Returns what was worked since it last started; it runs on.
    fn settle(&mut self, now: Instant) -> Option<Worked> {
        let worked = self.hold(now);
        self.hand = Hand::Running { since: now, left: self.left(now) };
        self.waiting = Waiting::No;
        worked
    }

    /// What was worked, once it is so much that it should not get lost if the program ends unexpectedly.
    pub fn save(&mut self, now: Instant) -> Option<Worked> {
        const MUCH: Duration = Duration::from_secs(5 * 60);
        self.unwritten(now).filter(|(_, time)| *time >= MUCH)?;
        self.settle(now)
    }

    /// Lets it run on `today` with what is left.
    fn run(&mut self, now: Instant, today: Day) {
        self.line.get_or_insert_with(|| Line { entry: TimeEntryId::new(), day: today });
        self.hand = Hand::Running { since: now, left: self.left(now) };
        self.waiting = Waiting::No;
    }

    /// A press starts it, interrupts it and lets it go on.
    pub fn press(&mut self, now: Instant, today: Day) -> Option<Worked> {
        match self.hand {
            Hand::Running { .. } => self.hold(now),
            Hand::Set | Hand::Held { .. } => {
                self.run(now, today);
                None
            }
        }
    }

    /// Interrupts it if it runs.
    pub fn interrupt(&mut self, now: Instant) -> Option<Worked> {
        self.hold(now)
    }

    /// Turns it to `length`: a stretch that did not start yet is as long from now on, else only the rest of it.
    /// A running one runs on.
    pub fn turn_to(&mut self, length: TimerLength, now: Instant) -> Option<Worked> {
        let left = length.duration();
        match self.hand {
            Hand::Set => {
                self.rhythm.set_length(self.stretch, length);
                None
            }
            Hand::Held { .. } => {
                self.hand = Hand::Held { left };
                None
            }
            Hand::Running { .. } => {
                let worked = self.settle(now);
                self.hand = Hand::Running { since: now, left };
                worked
            }
        }
    }

    /// Goes to the start of a stretch of this kind.
    pub fn choose(&mut self, stretch: Stretch, now: Instant) -> Option<Worked> {
        let worked = self.hold(now);
        self.set(stretch);
        worked
    }

    fn set(&mut self, stretch: Stretch) {
        self.stretch = stretch;
        self.hand = Hand::Set;
        self.line = None;
    }

    /// The time of work is for something else from now on; it goes on as it was.
    pub fn serve(&mut self, purpose: Purpose, now: Instant, today: Day) -> Option<Worked> {
        if purpose == self.purpose {
            return None;
        }
        let ran = self.is_running();
        let worked = self.hold(now);
        self.purpose = purpose;
        self.line = None;
        if ran {
            self.run(now, today);
        }
        worked
    }

    /// Runs for `purpose` as work, at once.
    pub fn start_for(&mut self, purpose: Purpose, now: Instant, today: Day) -> Option<Worked> {
        let worked = self.serve(purpose, now, today);
        if self.stretch != Stretch::Work {
            self.set(Stretch::Work);
        }
        if !self.is_running() {
            self.run(now, today);
        }
        worked
    }

    /// When it rings.
    pub fn rings_at(&self) -> Option<Instant> {
        match self.hand {
            Hand::Running { since, left } => Some(since + left),
            Hand::Set | Hand::Held { .. } => None,
        }
    }

    /// If the time is over by `now`, sets the timer to the stretch that comes next, for the user to start it; returns
    /// which one ended, with what was worked.
    pub fn ring(&mut self, now: Instant) -> Option<(Stretch, Option<Worked>)> {
        self.rings_at().filter(|&at| at <= now)?;
        let worked = self.hold(now);
        let ended = self.stretch;
        let next = match ended {
            Stretch::Work => {
                self.worked = self.worked.saturating_add(1);
                if self.worked >= self.rhythm.rounds.count() { Stretch::LongBreak } else { Stretch::ShortBreak }
            }
            Stretch::ShortBreak => Stretch::Work,
            Stretch::LongBreak => {
                self.worked = 0;
                Stretch::Work
            }
        };
        self.set(next);
        self.rang = Some(ended);
        Some((ended, worked))
    }

    /// The stretch at whose end it rang, until the user does something with it.
    pub fn rang(&self) -> Option<Stretch> {
        self.rang
    }

    /// The user is there: they know that it rang, and it waits anew from now on.
    pub fn is_heeded(&mut self, now: Instant) {
        self.rang = None;
        self.waiting = match self.waiting {
            Waiting::No => Waiting::No,
            Waiting::Since(_) | Waiting::Asks => Waiting::Since(now),
        };
    }

    /// Asks whether the user still works if it has waited for long; returns whether it does so from now on.
    pub fn wonder(&mut self, now: Instant) -> bool {
        let Waiting::Since(since) = self.waiting else { return false };
        let is_long = now.saturating_duration_since(since) >= Self::PATIENCE;
        if is_long {
            self.waiting = Waiting::Asks;
        }
        is_long
    }

    /// Whether it asks if the user still works.
    pub fn asks(&self) -> bool {
        self.waiting == Waiting::Asks
    }

    /// The user does something else: the rounds start anew with their next work.
    pub fn end_rounds(&mut self) {
        self.set(Stretch::Work);
        self.worked = 0;
        self.waiting = Waiting::No;
        self.rang = None;
    }
}

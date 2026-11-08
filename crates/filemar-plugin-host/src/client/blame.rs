//! Who is to blame when the host dies, and whether it may be restarted again.

use super::LossCause;
use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

/// Crashes with several plugins in a call each are ambiguous: every suspect gets a strike, two strikes disable.
const STRIKES_TO_DISABLE: u32 = 2;

/// Remembers strikes for the whole run of filemar.
#[derive(Default)]
pub struct Blame {
    strikes: HashMap<String, u32>,
}

impl Blame {
    /// Plugins to disable after the host was lost while `suspects` were in a call (for a hang: the calls that
    /// timed out). A single suspect is the culprit; without suspects (a crash on a plugin's own thread) nobody is.
    pub fn judge(&mut self, cause: LossCause, suspects: &[String]) -> Vec<String> {
        match (cause, suspects) {
            (_, []) => Vec::new(),
            (LossCause::Hang, _) | (LossCause::Crash, [_]) => suspects.to_vec(),
            (LossCause::Crash, _) => suspects
                .iter()
                .filter(|id| {
                    let strikes = self.strikes.entry((*id).clone()).or_default();
                    *strikes += 1;
                    *strikes >= STRIKES_TO_DISABLE
                })
                .cloned()
                .collect(),
        }
    }
}

/// At most `max` restarts within `window`; beyond that the host stays off.
pub struct RestartBudget {
    max: usize,
    window: Duration,
    recent: VecDeque<Instant>,
}

impl RestartBudget {
    pub fn new(max: usize, window: Duration) -> RestartBudget {
        RestartBudget { max, window, recent: VecDeque::new() }
    }

    /// Records a restart at `now`; false when the budget is used up.
    pub fn take(&mut self, now: Instant) -> bool {
        while self.recent.front().is_some_and(|&t| now.duration_since(t) > self.window) {
            self.recent.pop_front();
        }
        if self.recent.len() >= self.max {
            return false;
        }
        self.recent.push_back(now);
        true
    }

    /// Forgets past restarts (the user changed the plugins: a fresh start).
    pub fn reset(&mut self) {
        self.recent.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(names: &[&str]) -> Vec<String> {
        names.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn single_suspect_of_a_crash_is_disabled() {
        assert_eq!(Blame::default().judge(LossCause::Crash, &ids(&["git"])), ids(&["git"]));
    }

    #[test]
    fn crash_without_suspects_blames_nobody() {
        assert!(Blame::default().judge(LossCause::Crash, &[]).is_empty());
    }

    #[test]
    fn several_suspects_need_two_strikes() {
        let mut blame = Blame::default();
        assert!(blame.judge(LossCause::Crash, &ids(&["git", "tags"])).is_empty());
        assert_eq!(blame.judge(LossCause::Crash, &ids(&["tags", "bluray"])), ids(&["tags"]));
    }

    #[test]
    fn every_hanging_plugin_is_disabled() {
        assert_eq!(Blame::default().judge(LossCause::Hang, &ids(&["a", "b"])), ids(&["a", "b"]));
    }

    #[test]
    fn restart_budget_refuses_the_fourth_restart_in_the_window() {
        let mut budget = RestartBudget::new(3, Duration::from_secs(60));
        let t = Instant::now();
        assert!((0..3).all(|i| budget.take(t + Duration::from_secs(i))));
        assert!(!budget.take(t + Duration::from_secs(10)));
        assert!(budget.take(t + Duration::from_secs(61)));
    }
}

//! `FILEMAR_BENCH_ONLY=network`: the network monitor checks every network drive / mount within its time limit,
//! "This PC" loads fast and lists the drives, a folder that cannot be read shows its error at once; a network
//! location reported offline (simulated, no mapping is changed) is marked unreachable, opening it from the sidebar
//! shows a message instead of waiting, and it is reachable again once the simulation ends. Windows: a drive letter
//! made with `subst` appears in an open "This PC" and goes again.

use super::super::check::{Env, Flow, StepFn, act, frames, loaded, step};
use super::fs_util;
use filemar_core::virtual_folder::THIS_PC;
use filemar_platform::LocationGroup;
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct State {
    root: PathBuf,
    started: Option<Instant>,
    /// The network location taken offline, if there is one.
    offline: Option<PathBuf>,
    /// The drive letter made with `subst` (Windows).
    letter: Option<char>,
}

fn locations(e: &Env, group: LocationGroup) -> Vec<filemar_platform::Location> {
    e.shared().locations.get().map(|l| l.iter().filter(|l| l.group == group).cloned().collect()).unwrap_or_default()
}

fn reachable(e: &Env, path: &PathBuf) -> Option<bool> {
    e.shared().network.snapshot().states.get(path).map(|s| s.reachable)
}

pub fn steps() -> Vec<StepFn<State>> {
    vec![
        step(|_, e| {
            let ready = e.shared().network.snapshot().ready && e.shared().locations.get().is_some();
            if e.wait_while(!ready, Duration::from_secs(8)) { Flow::Wait } else { Flow::Next }
        }),
        act(|s: &mut State, e| {
            let snap = e.shared().network.snapshot();
            let list: Vec<String> = snap
                .locations
                .iter()
                .map(|l| {
                    let state =
                        snap.states.get(&l.path).map_or("?", |s| if s.reachable { "online" } else { "offline" });
                    format!("{} -> {} ({state})", l.path.display(), l.remote.as_deref().unwrap_or("-"))
                })
                .collect();
            e.check("The network monitor checked every network location in time", snap.ready, list.join(", "));
            s.started = Some(Instant::now());
            e.open_tab(PathBuf::from(THIS_PC));
        }),
        loaded(),
        act(|s: &mut State, e| {
            let secs = s.started.map_or(0.0, |t| t.elapsed().as_secs_f64());
            let shown = e.list_names().0;
            let drives = locations(e, LocationGroup::Drives).len() + locations(e, LocationGroup::Network).len();
            e.check(&format!("This PC loads within the time limit ({secs:.1} s)"), secs < 5.0, shown.join(", "));
            e.check(
                "This PC lists every drive and network location",
                shown.len() >= drives,
                format!("{drives} locations"),
            );
            s.root = fs_util::fresh_root("network");
            s.started = Some(Instant::now());
            e.open_tab(s.root.join("missing"));
        }),
        loaded(),
        act(|s: &mut State, e| {
            let secs = s.started.map_or(0.0, |t| t.elapsed().as_secs_f64());
            let (_, error) = e.list_messages();
            e.check(
                "A folder that cannot be read shows its error at once",
                error.is_some() && secs < 5.0,
                format!("{secs:.1} s: {error:?}"),
            );
            s.offline = locations(e, LocationGroup::Network).first().map(|l| l.path.clone());
            match &s.offline {
                Some(path) => e.shared().network.simulate_offline(path, true),
                None => e.note("no network drive or mount here: the offline checks are skipped"),
            }
        }),
        step(|s: &mut State, e| {
            let waiting = s.offline.as_ref().is_some_and(|p| reachable(e, p) != Some(false));
            if e.wait_while(waiting, Duration::from_secs(8)) { Flow::Wait } else { Flow::Next }
        }),
        act(|s: &mut State, e| {
            let Some(path) = s.offline.clone() else { return };
            let marked = e.shared().network.unreachable(&path);
            e.check(&format!("Offline {}: marked unreachable", path.display()), marked, "");
            e.root(|r, window, cx| r.bench_go_location(path, window, cx));
        }),
        frames(2),
        act(|s: &mut State, e| {
            let Some(path) = s.offline.clone() else { return };
            let text = e.list_messages().0.unwrap_or_default();
            let stayed = e.active_path() != path;
            let ok = stayed && text.contains("not reachable");
            e.check(&format!("Offline {}: opening it shows a message instead of waiting", path.display()), ok, text);
            e.shared().network.simulate_offline(&path, false);
        }),
        step(|s: &mut State, e| {
            let waiting = s.offline.as_ref().is_some_and(|p| reachable(e, p) != Some(true));
            if e.wait_while(waiting, Duration::from_secs(8)) { Flow::Wait } else { Flow::Next }
        }),
        act(|s: &mut State, e| {
            if let Some(path) = s.offline.clone() {
                let back = reachable(e, &path) == Some(true);
                e.check(&format!("Back online {}: reachable again", path.display()), back, "");
            }
            e.open_tab(PathBuf::from(THIS_PC));
        }),
        loaded(),
        // A letter from `subst` sends no device broadcast to the list: "This PC" showed it only after F5.
        act(|s: &mut State, e| {
            s.letter = ('P'..='Y').rev().find(|c| !std::path::Path::new(&format!("{c}:\\")).exists());
            let made = s.letter.is_some_and(|c| subst(&[&format!("{c}:"), &s.root.to_string_lossy()]));
            if !made {
                s.letter = None;
                e.note("no subst here (or no free letter): the drive letter checks are skipped");
            }
        }),
        until_letter(true),
        act(|s: &mut State, e| {
            let Some(c) = s.letter else { return };
            let (shown, names) = (shows_letter(e, c), e.list_names().0.join(", "));
            e.check(&format!("subst {c}: shows up in an open This PC"), shown, names);
            subst(&[&format!("{c}:"), "/d"]);
        }),
        until_letter(false),
        act(|s: &mut State, e| {
            if let Some(c) = s.letter.take() {
                let (shown, names) = (shows_letter(e, c), e.list_names().0.join(", "));
                e.check(&format!("subst {c}: /d: gone from This PC"), !shown, names);
            }
            fs_util::remove_tree(&s.root);
        }),
    ]
}

/// Runs `subst` with `args`; false where there is no such program or it failed.
fn subst(args: &[&str]) -> bool {
    std::process::Command::new("subst").args(args).status().is_ok_and(|s| s.success())
}

fn shows_letter(e: &mut Env, letter: char) -> bool {
    e.list_names().0.iter().any(|name| name.contains(&format!("({letter}:)")))
}

/// Waits up to 8 s for the subst letter to be listed (`true`) or gone.
fn until_letter(listed: bool) -> StepFn<State> {
    step(move |s: &mut State, e| {
        let waiting = s.letter.is_some_and(|c| shows_letter(e, c) != listed);
        if e.wait_while(waiting, Duration::from_secs(8)) { Flow::Wait } else { Flow::Next }
    })
}

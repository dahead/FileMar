//! The plugins self-test's UI part: status bar progress, tinted rows and cell texts in a real folder, the editable
//! virtual folder "Text files" (preselection, default view and grouping, Delete in it, the refresh afterwards,
//! Ctrl+Z / redo), and the benchmarks on the virtual folder "All files" with the 100k folder: listing it with folder
//! data (cell texts for every item), selecting every item by path and by pattern, and the memory budget after.

use super::super::check::{Env, Flow, StepFn, loaded, step};
use super::super::plugin_setup::FAULT_ID;
use super::plugins::{State, call, checked, fields, selected, text, until};
use crate::commands::Cmd;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// The fault plugin's virtual folder `id`.
fn virtual_folder(id: &str) -> PathBuf {
    PathBuf::from(format!("{}{FAULT_ID}/{id}", filemar_plugin_api::abi::VIRTUAL_PREFIX))
}

/// Name, tinted row and "Initial" cell of each shown item.
fn row(e: &Env, name: &str) -> Option<(bool, Option<String>)> {
    let rows = e.read(|r, cx| {
        r.active_list().map(|l| l.read(cx).bench_plugin_rows(FAULT_ID, "initial", Some(name))).unwrap_or_default()
    });
    rows.into_iter().next().map(|(_, tint, cell)| (tint, cell))
}

fn shown(e: &Env, name: &str) -> bool {
    e.list_names().0.iter().any(|n| n == name)
}

/// Waits until `done`; a question that opens meanwhile (a delete's) is answered with Enter.
fn until_confirming(limit: Duration, done: impl Fn(&State, &Env) -> bool + 'static) -> StepFn<State> {
    step(move |s: &mut State, e: &mut Env| {
        if e.read(|r, _| r.bench_confirm_open()) {
            e.key("enter");
        }
        let busy = !s.off && !done(s, e);
        if e.wait_while(busy, limit) { Flow::Wait } else { Flow::Next }
    })
}

pub fn steps(v: &mut Vec<StepFn<State>>) {
    progress(v);
    flood(v);
    marks(v);
    text_files(v);
    big_folder(v);
}

/// "Fault status bar progress": shown in the status bar, not as a card, gone at its end.
fn progress(v: &mut Vec<StepFn<State>>) {
    let in_bar = |e: &Env| e.shared().plugins.notes.in_status_bar().map(|c| c.title.clone()).collect::<Vec<_>>();
    v.push(checked(|_, e| {
        e.root(|r, _, cx| r.run_plugin_command("plugin.fault.progress-bar", None, cx)).unwrap_or(())
    }));
    v.push(until(Duration::from_secs(5), move |s, e| s.off || !in_bar(e).is_empty()));
    v.push(checked(move |_, e| {
        let bar = in_bar(e);
        let cards = e.shared().plugins.notes.cards().count();
        let ok = bar.len() == 1 && bar[0] == "Fault status bar progress" && cards == 0;
        e.check("Status bar progress: in the status bar, no card", ok, format!("{bar:?}, {cards} cards"));
    }));
    v.push(until(Duration::from_secs(15), move |s, e| s.off || in_bar(e).is_empty()));
    v.push(checked(move |_, e| e.check("Status bar progress: gone at its end", in_bar(e).is_empty(), "")));
}

/// Changes of the shared state since the start (counted from the flood on).
static CHANGES: AtomicU64 = AtomicU64::new(0);
/// [`CHANGES`] when the flood started.
static FLOOD_START: AtomicU64 = AtomicU64::new(0);
/// The counting observer is registered.
static COUNTING: AtomicBool = AtomicBool::new(false);

/// `flood`: log lines, progress updates and status item texts as fast as the plugin can send them. The shared state
/// (whose change builds every window's bars and wakes every list) changes a few times, not for each message
/// (`plugins/pump.rs`, the host's pacing), and the newest state arrives.
fn flood(v: &mut Vec<StepFn<State>>) {
    const N: usize = 300;
    let last = N - 1;
    v.push(checked(|_, e| {
        if !COUNTING.swap(true, Ordering::Relaxed) {
            let count = |_: &mut crate::app::Root, _: &mut gpui::Context<crate::app::Root>| {
                CHANGES.fetch_add(1, Ordering::Relaxed);
            };
            e.root(|_, _, cx| cx.observe_global::<crate::shared::Shared>(count).detach());
        }
        FLOOD_START.store(CHANGES.load(Ordering::Relaxed), Ordering::Relaxed);
    }));
    call(v, |_| fields(&["flood", &N.to_string()]), |s, e| e.check("flood: answered", s.reply.ok, s.reply.text()));
    let state = |e: &Env| {
        let plugins = &e.shared().plugins;
        let item = plugins.ui.status_items().iter().find(|i| i.plugin == FAULT_ID && i.id == "state");
        let logged = plugins.log(FAULT_ID).back().map(|l| l.text.clone()).unwrap_or_default();
        let card = plugins.notes.cards().any(|c| c.title == "Fault flood");
        (item.map(|i| i.text.clone()).unwrap_or_default(), logged, card)
    };
    let arrived = move |e: &Env| {
        let (item, logged, card) = state(e);
        item == format!("Fault: flood {last}") && logged == format!("flood {last}") && !card
    };
    v.push(until(Duration::from_secs(10), move |s, e| s.off || arrived(e)));
    v.push(checked(move |_, e| {
        let changes = CHANGES.load(Ordering::Relaxed) - FLOOD_START.load(Ordering::Relaxed);
        let (item, logged, card) = state(e);
        e.check(
            &format!("flood of {N} log lines, progress updates and status texts: the newest state arrives"),
            arrived(e),
            format!("item {item:?}, log {logged:?}, card shown {card}"),
        );
        e.check(
            &format!("flood: the shared state changed {changes} times for {} messages", 3 * N),
            changes <= 20,
            String::new(),
        );
    }));
}

/// Folder `c/`: the "e" mark tints echo.txt's row, every text file gets its initial as a cell text.
fn marks(v: &mut Vec<StepFn<State>>) {
    v.push(checked(|s, e| {
        let c = s.dir("c");
        let _ = std::fs::create_dir_all(&c);
        for name in ["echo.txt", "fox.txt", "note.md"] {
            let _ = std::fs::write(c.join(name), name);
        }
        e.open_tab(c);
    }));
    v.push(loaded());
    v.push(until(Duration::from_secs(10), |s, e| s.off || row(e, "fox.txt").is_some_and(|r| r.1.is_some())));
    v.push(checked(|_, e| {
        let (echo, fox, note) = (row(e, "echo.txt"), row(e, "fox.txt"), row(e, "note.md"));
        let ok = echo == Some((true, Some("E".into())))
            && fox == Some((false, Some("F".into())))
            && note == Some((false, None));
        e.check("MARK_TINT_ROW and cell texts in a real folder", ok, format!("{echo:?} {fox:?} {note:?}"));
    }));
}

/// The editable virtual folder: defaults and preselection the first time, Delete, refresh, undo and redo.
fn text_files(v: &mut Vec<StepFn<State>>) {
    v.push(checked(|_, e| e.open_tab(virtual_folder("texts"))));
    v.push(loaded());
    v.push(until(Duration::from_secs(10), |s, e| s.off || shown(e, "fox.txt")));
    v.push(checked(|_, e| {
        let sel = e.list_names().2;
        let has = |n: &str| sel.iter().any(|x| x == n);
        let wrong = sel.iter().filter(|n| !n.trim_end_matches(".txt").contains('e')).count();
        let ok = has("echo.txt") && !has("fox.txt") && wrong == 0;
        e.check("Virtual folder: the names with an \"e\" preselected", ok, format!("{} selected", sel.len()));
        let (mode, grouping) = e.read(|r, cx| {
            let list = r.active_list().map(|l| l.read(cx));
            list.map(|l| (Some(l.mode()), l.grouping().1.to_owned())).unwrap_or_default()
        });
        let ok = mode == Some(filemar_core::settings::ViewMode::Details) && grouping.ends_with("fault");
        e.check("Virtual folder: its default view and grouping", ok, format!("{mode:?} {grouping}"));
        let echo = row(e, "echo.txt");
        e.check(
            "Virtual folder: tinted row and cell text",
            echo == Some((true, Some("E".into()))),
            format!("{echo:?}"),
        );
        e.select(&["fox.txt"]);
        e.run(Cmd::Delete);
    }));
    let fox = |s: &State| s.dir("c").join("fox.txt").exists();
    v.push(until_confirming(Duration::from_secs(10), move |s, e| !fox(s) && !shown(e, "fox.txt")));
    v.push(checked(move |s, e| {
        let ok = !fox(s) && !shown(e, "fox.txt") && shown(e, "echo.txt");
        e.check("Delete in the editable virtual folder, then its refresh", ok, selected(e));
        e.run(Cmd::Undo);
    }));
    v.push(until(Duration::from_secs(10), move |s, e| s.off || (fox(s) && shown(e, "fox.txt"))));
    v.push(checked(move |s, e| {
        e.check(
            "Ctrl+Z brings it back into the virtual folder",
            fox(s) && shown(e, "fox.txt"),
            format!("on disk: {}, shown: {}", fox(s), shown(e, "fox.txt")),
        );
        e.run(Cmd::Redo);
    }));
    v.push(until(Duration::from_secs(10), move |s, e| s.off || (!fox(s) && !shown(e, "fox.txt"))));
    v.push(checked(move |s, e| {
        e.check("Redo deletes it again", !fox(s) && !shown(e, "fox.txt"), "");
        e.run(Cmd::Undo);
    }));
    v.push(until(Duration::from_secs(10), move |s, _| s.off || fox(s)));
}

/// "All files" with the 100k folder: listing with cell texts, selecting all by path and by pattern, memory.
fn big_folder(v: &mut Vec<StepFn<State>>) {
    call(
        v,
        |_| fields(&["all", &text(&super::super::folder::path())]),
        |s, e| {
            e.check("The virtual folder \"All files\" lists the 100k folder", s.reply.ok, s.reply.text());
            s.started = Some(Instant::now());
            e.open_tab(virtual_folder("all"));
        },
    );
    let files = super::super::folder::FILES;
    v.push(until(Duration::from_secs(120), move |s, e| s.off || (e.list_loaded() && e.list_names().0.len() == files)));
    v.push(checked(move |s, e| {
        let ms = s.started.map_or(0.0, |t| t.elapsed().as_secs_f64() * 1000.0);
        let count = e.list_names().0.len();
        e.check(
            &format!("Virtual folder with {files} items listed in {ms:.0} ms"),
            count == files,
            format!("{count} shown"),
        );
    }));
    v.push(until(Duration::from_secs(60), |s, e| s.off || row(e, "file 099999.pdf").is_some_and(|r| r.1.is_some())));
    v.push(checked(move |s, e| {
        let ms = s.started.map_or(0.0, |t| t.elapsed().as_secs_f64() * 1000.0);
        let cells =
            e.read(|r, cx| r.active_list().map_or(0, |l| l.read(cx).bench_plugin_cells(FAULT_ID, "initial", "F")));
        e.check(
            &format!("Folder data with {files} cell texts shown after {ms:.0} ms"),
            cells == files,
            format!("{cells} cells"),
        );
    }));
    // The plugin makes the 100k paths itself, so the memory check below counts filemar's memory, not the
    // self-test's own lists.
    call(
        v,
        move |_| {
            let folder = super::super::folder::path().to_string_lossy().into_owned();
            fields(&["select", "replace", "numbered", &folder, "-", &files.to_string()])
        },
        move |s, e| {
            let ms = s.reply.micros as f64 / 1000.0;
            let n = e.list_names().2.len();
            e.check(
                &format!("Select {files} paths in the virtual folder: {ms:.0} ms"),
                s.reply.is(&files.to_string()) && n == files,
                s.reply.text(),
            );
        },
    );
    call(
        v,
        |_| fields(&["select", "replace", "pattern", "-", "-", "*.txt"]),
        |s, e| {
            let ms = s.reply.micros as f64 / 1000.0;
            let n = e.list_names().2.len();
            let ok = s.reply.ok && s.reply.value == n.to_string() && n > 0;
            e.check(
                &format!("Select by pattern in the virtual folder: {ms:.0} ms"),
                ok,
                format!("{} matched", s.reply.value),
            );
        },
    );
    // The memory held with the folder shown and selected, not the selection request's short peak: freed memory goes
    // back first, as it does once filemar is idle.
    v.push(super::super::check::sleep(Duration::from_secs(1)));
    v.push(checked(|_, e| {
        let budget = super::super::memory::BUDGET_MB;
        crate::allocator::release_free_memory();
        let own = crate::allocator::own_memory(e.shared().platform).map(|b| b as f64 / (1024.0 * 1024.0));
        let ok = own.is_none_or(|mb| mb <= budget);
        let detail =
            own.map_or("own memory not available here".into(), |mb| format!("{mb:.1} MB (budget {budget:.0} MB)"));
        e.check("Own memory with the 100k virtual folder", ok, detail);
    }));
    // After the memory check (the reply's short peak is not the folder's). Below the limit of a reply (`list/plugin_info.rs` `MAX_REPLY_TEXT`): a 100k list is handed over whole.
    call(
        v,
        |_| fields(&["list"]),
        move |s, e| {
            let ms = s.reply.micros as f64 / 1000.0;
            e.check(
                &format!("get_list of the {files} items: {ms:.0} ms"),
                s.reply.is(&files.to_string()) && s.reply.lines.len() == files,
                s.reply.text(),
            );
            s.reply.lines = Vec::new();
        },
    );
    v.push(checked(|_, e| e.run(Cmd::CloseTab)));
}

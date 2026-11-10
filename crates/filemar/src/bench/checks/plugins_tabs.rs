//! The plugins self-test's tab and window part: `tab_action` (pin, groups, view, sort, grouping, filter, activate,
//! close) checked through `get_windows` and the list itself, and `run_command`.

use super::super::check::{Env, StepFn, loaded};
use super::plugins::{State, call, checked, fields, selected, text};
use filemar_core::listing::group::GroupBy;
use filemar_core::settings::ViewMode;

/// A tab row of the `windows` call: window, tab id, folder, pinned, group id, group name, view.
fn row(s: &State, tab: u64) -> Option<Vec<String>> {
    let id = tab.to_string();
    s.reply.lines.iter().map(|l| l.split('\t').map(str::to_owned).collect::<Vec<_>>()).find(|r| r[1] == id)
}

/// The tab id of the measured window's tab showing `folder`, from a `windows` reply.
fn tab_of(s: &State, e: &Env, folder: &str) -> u64 {
    let own = e.own_id();
    let rows = s.reply.lines.iter().map(|l| l.split('\t').collect::<Vec<_>>());
    rows.filter(|r| r.len() > 2 && r[0] == own && r[2] == folder).find_map(|r| r[1].parse().ok()).unwrap_or(0)
}

fn tab(id: u64, action: &str, args: &[&str]) -> Vec<String> {
    let mut f = vec!["tab".to_owned(), id.to_string(), action.to_owned()];
    f.extend(args.iter().map(|a| (*a).to_owned()));
    f
}

/// Checks the tab `s.tab_a` in a `windows` reply: `(pinned, group id, group name)` as `want` says.
fn tab_state(
    label: &'static str,
    want: impl Fn(&State, &[String]) -> bool + 'static,
) -> impl FnMut(&mut State, &mut Env) {
    move |s, e| {
        let row = row(s, s.tab_a);
        let ok = row.as_deref().is_some_and(|r| r.len() > 6 && want(s, r));
        e.check(label, ok, format!("{row:?}"));
    }
}

/// The active list's file names in the shown order (folders left out).
fn files(e: &Env) -> String {
    e.list_names().0.into_iter().filter(|n| n.contains('.')).collect::<Vec<_>>().join(",")
}

fn grouping(e: &Env) -> (GroupBy, String) {
    e.read(|r, cx| {
        r.active_list().map(|l| (l.read(cx).grouping().0, l.read(cx).grouping().1.to_owned())).unwrap_or_default()
    })
}

fn mode(e: &Env) -> Option<ViewMode> {
    e.read(|r, cx| r.active_list().map(|l| l.read(cx).mode()))
}

pub fn steps(v: &mut Vec<StepFn<State>>) {
    call(
        v,
        |_| fields(&["windows"]),
        |s, e| {
            s.tab_a = tab_of(s, e, &text(&s.dir("a")));
            e.check("get_windows: the tab's id and folder", s.reply.ok && s.tab_a != 0, s.reply.lines.join(" | "));
        },
    );
    call(v, |s| tab(s.tab_a, "pin", &[]), |s, e| e.check("tab_action: pin", s.reply.ok, s.reply.text()));
    call(v, |_| fields(&["windows"]), tab_state("get_windows: the tab is pinned", |_, r| r[3] == "true"));
    call(v, |s| tab(s.tab_a, "unpin", &[]), |s, e| e.check("tab_action: unpin", s.reply.ok, s.reply.text()));
    call(
        v,
        |s| tab(s.tab_a, "new-group", &["Fault group"]),
        |s, e| {
            s.group = s.reply.value.parse().unwrap_or(0);
            e.check("tab_action: a new group returns its id", s.reply.ok && s.group != 0, s.reply.text());
        },
    );
    call(
        v,
        |_| fields(&["windows"]),
        tab_state("get_windows: unpinned, in the new group", |s, r| {
            r[3] == "false" && r[4] == s.group.to_string() && r[5] == "Fault group"
        }),
    );
    call(
        v,
        |s| tab(s.tab_a, "rename-group", &[&s.group.to_string(), "Renamed group"]),
        |s, e| {
            e.check("tab_action: rename the group", s.reply.ok, s.reply.text());
        },
    );
    call(v, |_| fields(&["windows"]), tab_state("get_windows: the group's new name", |_, r| r[5] == "Renamed group"));
    call(v, |s| tab(s.tab_a, "ungroup", &[]), |s, e| e.check("tab_action: ungroup", s.reply.ok, s.reply.text()));
    call(v, |_| fields(&["windows"]), tab_state("get_windows: no group", |_, r| r[4] == "0"));
    call(
        v,
        |s| tab(s.tab_a, "view", &["list"]),
        |s, e| {
            let now = mode(e);
            e.check(
                "tab_action: view list",
                s.reply.ok && now == Some(ViewMode::List),
                format!("{} {now:?}", s.reply.text()),
            );
        },
    );
    call(
        v,
        |s| tab(s.tab_a, "view", &["details"]),
        |s, e| {
            e.check("tab_action: view details", s.reply.ok && mode(e) == Some(ViewMode::Details), s.reply.text());
        },
    );
    call(
        v,
        |s| tab(s.tab_a, "sort", &["size", "1"]),
        |s, e| {
            let now = files(e);
            let ok = s.reply.ok && now == "delta.md,beta.txt,gamma.txt,alpha.txt";
            e.check("tab_action: sort by size, descending", ok, format!("{} {now}", s.reply.text()));
        },
    );
    call(
        v,
        |s| tab(s.tab_a, "sort", &["plugin:initial", "0"]),
        |s, e| {
            e.check("tab_action: sort by the plugin's column", s.reply.ok, format!("{} {}", s.reply.text(), files(e)));
        },
    );
    call(
        v,
        |s| tab(s.tab_a, "sort", &["plugin:nothing", "0"]),
        |s, e| {
            e.check("tab_action: an unknown plugin column is refused", !s.reply.ok, s.reply.text());
        },
    );
    call(
        v,
        |s| tab(s.tab_a, "sort", &["name", "0"]),
        |s, e| {
            let now = files(e);
            let ok = s.reply.ok && now == "alpha.txt,beta.txt,delta.md,gamma.txt";
            e.check("tab_action: sort by name", ok, format!("{} {now}", s.reply.text()));
        },
    );
    call(
        v,
        |s| tab(s.tab_a, "group", &["type"]),
        |s, e| {
            let now = grouping(e);
            e.check(
                "tab_action: group by type",
                s.reply.ok && now.0 == GroupBy::Type,
                format!("{} {now:?}", s.reply.text()),
            );
        },
    );
    call(
        v,
        |s| tab(s.tab_a, "group", &["plugin:fault"]),
        |s, e| {
            let now = grouping(e);
            e.check("tab_action: group by the plugin's column", s.reply.ok && !now.1.is_empty(), format!("{now:?}"));
        },
    );
    call(
        v,
        |s| tab(s.tab_a, "group", &["-"]),
        |s, e| {
            let now = grouping(e);
            let ok = s.reply.ok && now.0 == GroupBy::None && now.1.is_empty();
            e.check("tab_action: no grouping", ok, format!("{} {now:?}", s.reply.text()));
        },
    );
    call(
        v,
        |s| tab(s.tab_a, "filter", &["alp"]),
        |s, e| {
            let shown = e.list_names().0.join(",");
            e.check(
                "tab_action: quick filter",
                s.reply.ok && shown == "alpha.txt",
                format!("{} {shown}", s.reply.text()),
            );
        },
    );
    call(
        v,
        |s| tab(s.tab_a, "filter", &[""]),
        |s, e| {
            let shown = e.list_names().0.len();
            e.check(
                "tab_action: clear the filter",
                s.reply.ok && shown == 5,
                format!("{} {shown} shown", s.reply.text()),
            );
            e.open_tab(s.dir("b"));
        },
    );
    v.push(loaded());
    call(
        v,
        |_| fields(&["windows"]),
        |s, e| {
            s.tab_b = tab_of(s, e, &text(&s.dir("b")));
            e.check("get_windows: the second tab", s.tab_b != 0, s.reply.lines.join(" | "));
        },
    );
    call(
        v,
        |s| tab(s.tab_a, "activate", &[]),
        |s, e| {
            let at = e.active_path();
            e.check(
                "tab_action: activate",
                s.reply.ok && at == s.dir("a"),
                format!("{} {}", s.reply.text(), at.display()),
            );
        },
    );
    call(v, |s| tab(s.tab_b, "close", &[]), |s, e| e.check("tab_action: close", s.reply.ok, s.reply.text()));
    call(
        v,
        |_| fields(&["windows"]),
        |s, e| {
            let gone = row(s, s.tab_b).is_none() && row(s, s.tab_a).is_some();
            e.check("get_windows: the closed tab is gone", gone, s.reply.lines.join(" | "));
        },
    );
    v.push(loaded());
    call(
        v,
        |_| fields(&["run", "SelectAll"]),
        |s, e| {
            let now = selected(e);
            let ok = s.reply.ok && now == "alpha.txt,beta.txt,delta.md,gamma.txt,sub";
            e.check("run_command: Select all", ok, format!("{} {now}", s.reply.text()));
        },
    );
    call(
        v,
        |_| fields(&["run", "NoSuchCommand"]),
        |s, e| {
            e.check("run_command: an unknown id is refused", !s.reply.ok, s.reply.text());
        },
    );
    v.push(checked(|_, e| e.select(&[])));
}

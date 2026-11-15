//! Plugins in host processes of their own (`process = "own"`): a crash or a hang ends only that process, queries
//! are answered across processes, and an empty list ends every process before `Idle`.

mod common;

use common::{Harness, lost, quick};
use filemar_plugin_host::client::{Heartbeat, HostEvent, ListInfo, LossCause, Query, Reply, SelectionInfo};

/// Waits until each of `ids` is loaded (in any order).
fn load_all(h: &Harness, ids: &[&str]) {
    let mut left: Vec<&str> = ids.to_vec();
    while !left.is_empty() {
        let events = h.until(|e| matches!(e, HostEvent::Loaded { .. }));
        if let Some(HostEvent::Loaded { plugin }) = events.last() {
            left.retain(|id| id != plugin);
        }
    }
}

#[test]
fn a_crash_in_a_process_of_its_own_leaves_the_other_plugins_running() {
    let h = Harness::new(Heartbeat::default());
    h.host.set_plugins(vec![h.own_spec("bad", "bad"), h.spec("good", "good"), h.own_spec("other", "other")]);
    load_all(&h, &["bad", "good", "other"]);

    let call = h.invoke("bad", "crash");
    let events = h.until(|e| matches!(e, HostEvent::Disabled { .. }));
    assert!(events.contains(&HostEvent::CallDone { call, ok: false }), "{events:#?}");
    assert!(events.iter().any(|e| lost(e, LossCause::Crash, &["bad"])), "{events:#?}");
    assert_eq!(events.last(), Some(&HostEvent::Disabled { plugin: "bad".into(), cause: LossCause::Crash }));
    let lost_count = events.iter().filter(|e| matches!(e, HostEvent::HostLost { .. })).count();
    assert_eq!(lost_count, 1, "{events:#?}");

    // The shared plugin and the one in the other process of its own answer without loading again.
    for plugin in ["good", "other"] {
        let ok = h.invoke(plugin, "ok");
        let events = h.until(|e| *e == HostEvent::CallDone { call: ok, ok: true });
        assert!(!events.iter().any(|e| matches!(e, HostEvent::Loaded { .. } | HostEvent::HostLost { .. })));
    }
}

#[test]
fn a_hang_in_a_process_of_its_own_is_the_plugins_and_giving_up_ends_only_that_process() {
    let h = Harness::new(quick());
    h.host.set_plugins(vec![h.own_spec("slow", "slow"), h.spec("good", "good")]);
    load_all(&h, &["slow", "good"]);
    let call = h.invoke("slow", "hang");
    let silent = HostEvent::NotResponding { plugin: Some("slow".into()) };
    h.until(|e| *e == silent);
    h.host.keep_waiting(Some("slow"));
    h.until(|e| *e == silent);
    h.host.give_up(Some("slow"));
    let events = h.until(|e| matches!(e, HostEvent::Disabled { .. }));
    assert!(events.contains(&HostEvent::CallDone { call, ok: false }), "{events:#?}");
    assert!(events.iter().any(|e| lost(e, LossCause::Hang, &["slow"])), "{events:#?}");
    assert_eq!(events.last(), Some(&HostEvent::Disabled { plugin: "slow".into(), cause: LossCause::Hang }));
    let ok = h.invoke("good", "ok");
    let events = h.until(|e| *e == HostEvent::CallDone { call: ok, ok: true });
    assert!(!events.iter().any(|e| matches!(e, HostEvent::Loaded { .. })), "{events:#?}");
}

#[test]
fn queries_of_plugins_in_two_processes_are_answered_by_their_own_numbers() {
    let h = Harness::new(Heartbeat::default());
    h.host.set_plugins(vec![h.own_spec("mine", "mine"), h.spec("shared", "shared")]);
    load_all(&h, &["mine", "shared"]);
    let calls = [h.invoke("mine", "query"), h.invoke("shared", "query")];
    let (mut queries, mut seen) = (Vec::new(), Vec::new());
    let done = |seen: &[HostEvent]| {
        calls.iter().all(|call| seen.iter().any(|e| matches!(e, HostEvent::CallDone { call: c, .. } if c == call)))
    };
    // The calls' answers may come in any order, between the queries of the other call.
    while queries.len() < 10 || !done(&seen) {
        let events = h.until(|e| matches!(e, HostEvent::Query { .. } | HostEvent::CallDone { .. }));
        if let Some(HostEvent::Query { query, request, .. }) = events.last() {
            queries.push(*query);
            let reply = match request {
                Query::List(_) => {
                    Reply::List(ListInfo { folder: "/w".into(), selected: vec![0], ..ListInfo::default() })
                }
                Query::Windows => Reply::Windows(Vec::new()),
                Query::Clipboard => Reply::FAILED,
                Query::Selections => Reply::Selections(vec![SelectionInfo::default()]),
                Query::Select(select) => Reply::ok(select.paths.len() as u64 + 1),
                other => panic!("unexpected {other:?}"),
            };
            h.host.reply(*query, reply);
        }
        seen.extend(events);
    }
    queries.sort_unstable();
    queries.dedup();
    assert_eq!(queries.len(), 10, "the processes' numbers differ for filemar");
    for call in calls {
        assert!(seen.contains(&HostEvent::CallDone { call, ok: true }), "{seen:#?}");
    }
}

#[test]
fn emptying_the_list_ends_every_process_before_idle() {
    let h = Harness::new(Heartbeat::default());
    h.host.set_plugins(vec![h.own_spec("mine", "mine"), h.spec("shared", "shared")]);
    load_all(&h, &["mine", "shared"]);
    h.host.set_plugins(Vec::new());
    let events = h.until(|e| *e == HostEvent::Idle);
    for plugin in ["mine", "shared"] {
        assert!(events.contains(&HostEvent::Unloaded { plugin: plugin.into() }), "{events:#?}");
    }
    assert_eq!(events.iter().filter(|e| **e == HostEvent::Idle).count(), 1);
}

#[test]
fn a_plugin_moved_into_a_process_of_its_own_loads_there_after_leaving_the_shared_one() {
    let h = Harness::new(Heartbeat::default());
    h.host.set_plugins(vec![h.spec("moving", "moving"), h.spec("stays", "stays")]);
    load_all(&h, &["moving", "stays"]);
    h.host.set_plugins(vec![h.own_spec("moving", "moving"), h.spec("stays", "stays")]);
    let events = h.until(|e| matches!(e, HostEvent::Loaded { plugin } if plugin == "moving"));
    let unloaded = events.iter().position(|e| *e == HostEvent::Unloaded { plugin: "moving".into() });
    assert!(unloaded.is_some_and(|at| at + 1 < events.len()), "unloaded before it loads again: {events:#?}");
    let ok = h.invoke("moving", "ok");
    h.until(|e| *e == HostEvent::CallDone { call: ok, ok: true });
}

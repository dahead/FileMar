//! The plugins self-test's file operations: every `OP_*` on the temp folder (new folder / file, copy with each
//! conflict policy, copy-as with `OPF_SELECT`, move, rename, rename-many, undo and redo, compress in each format,
//! extract, links, attributes, trash / restore, delete with its question, emptying the trash cancelled at the
//! question – the user's trash is never emptied) and `cancel_operation`.

use super::super::check::{Env, Flow, StepFn, step};
use super::plugins::{State, answer, call, checked, fields, op, op_end, selected, send, text, until};
use std::path::Path;
use std::time::Duration;

/// `op <kind> <conflict> <select> <args…>` with paths below `a/` given by name.
fn op_a(
    kind: &'static str,
    conflict: &'static str,
    select: bool,
    target: Option<&'static str>,
    names: &'static [&'static str],
) -> impl Fn(&State) -> Vec<String> {
    move |s| {
        let mut f = fields(&["op", kind, conflict, if select { "1" } else { "0" }]);
        f.extend(target.map(|t| text(&s.root.join(t))));
        f.extend(names.iter().map(|n| s.a(n)));
        f
    }
}

/// Logs the operation's end and `ok` (which must also hold).
fn ended(e: &mut Env, s: &State, label: &str, ok: bool) {
    e.check(label, s.reply.ok && s.op == "done" && ok, format!("{} → {}", s.reply.text(), s.op));
}

fn exists(s: &State, rel: &str) -> bool {
    s.root.join(rel).symlink_metadata().is_ok()
}

/// Whether a file named `name` is anywhere below `dir`.
fn contains_file(dir: &Path, name: &str) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else { return false };
    entries.flatten().any(|e| {
        let path = e.path();
        if path.is_dir() { contains_file(&path, name) } else { e.file_name() == name }
    })
}

/// Waits for a question (a delete's), then answers it with `key` ("enter": the first button, "escape": Cancel).
fn answer_question(v: &mut Vec<StepFn<State>>, key: &'static str) {
    v.push(until(Duration::from_secs(10), |s: &mut State, e| {
        s.off || !s.reply.ok || e.read(|r, _| r.bench_confirm_open())
    }));
    v.push(checked(move |s, e| {
        let open = e.read(|r, _| r.bench_confirm_open());
        e.check("the plugin's delete asks first", open, s.reply.text());
        e.key(key);
    }));
}

pub fn steps(v: &mut Vec<StepFn<State>>) {
    op(
        v,
        |s| vec!["op".into(), "new-folder".into(), "ask".into(), "0".into(), s.a("made")],
        |s, e| {
            ended(e, s, "OP_NEW_FOLDER", s.dir("a").join("made").is_dir());
        },
    );
    op(
        v,
        |s| vec!["op".into(), "new-file".into(), "ask".into(), "0".into(), s.a("made/new.txt")],
        |s, e| {
            ended(e, s, "OP_NEW_FILE", s.dir("a").join("made").join("new.txt").is_file());
        },
    );
    op(v, op_a("copy", "ask", false, Some("b"), &["alpha.txt"]), |s, e| {
        ended(e, s, "OP_COPY", exists(s, "b/alpha.txt"))
    });
    let alphas = |s: &State| super::fs_util::names(&s.dir("b")).iter().filter(|n| n.starts_with("alpha")).count();
    op(v, op_a("copy", "keep-both", false, Some("b"), &["alpha.txt"]), move |s, e| {
        ended(e, s, "OP_COPY, conflict: keep both", alphas(s) == 2);
    });
    op(v, op_a("copy", "skip", false, Some("b"), &["alpha.txt"]), move |s, e| {
        ended(e, s, "OP_COPY, conflict: skip", alphas(s) == 2);
    });
    op(v, op_a("copy", "replace", false, Some("b"), &["alpha.txt"]), move |s, e| {
        ended(e, s, "OP_COPY, conflict: replace", alphas(s) == 2);
    });
    op(
        v,
        |s| vec!["op".into(), "copy-as".into(), "ask".into(), "1".into(), s.a("alpha.txt"), s.a("alpha copy.txt")],
        |s, e| {
            ended(e, s, "OP_COPY_AS", exists(s, "a/alpha copy.txt"));
        },
    );
    v.push(until(Duration::from_secs(5), |_, e| selected(e) == "alpha copy.txt"));
    v.push(checked(|_, e| e.check("OPF_SELECT selects the result", selected(e) == "alpha copy.txt", selected(e))));
    op(
        v,
        |s| vec!["op".into(), "move".into(), "ask".into(), "0".into(), s.a("sub"), text(&s.dir("b").join("alpha.txt"))],
        |s, e| {
            ended(e, s, "OP_MOVE", exists(s, "a/sub/alpha.txt") && !exists(s, "b/alpha.txt"));
        },
    );
    op(
        v,
        |s| vec!["op".into(), "rename".into(), "ask".into(), "0".into(), s.a("beta.txt"), "bravo.txt".into()],
        |s, e| {
            ended(e, s, "OP_RENAME", exists(s, "a/bravo.txt") && !exists(s, "a/beta.txt"));
        },
    );
    op(
        v,
        |s| {
            let mut f = fields(&["op", "rename-many", "ask", "0"]);
            f.extend([s.a("gamma.txt"), "golf.txt".into(), s.a("delta.md"), "dash.md".into()]);
            f
        },
        |s, e| ended(e, s, "OP_RENAME_MANY", exists(s, "a/golf.txt") && exists(s, "a/dash.md")),
    );
    let renamed = |s: &State| exists(s, "a/golf.txt") && exists(s, "a/dash.md");
    let original = |s: &State| exists(s, "a/gamma.txt") && exists(s, "a/delta.md");
    call(v, |_| fields(&["undo"]), |s, e| e.check("undo answers OK once it started", s.reply.ok, s.reply.text()));
    v.push(until(Duration::from_secs(10), move |s, _| s.off || original(s)));
    v.push(checked(move |s, e| e.check("undo reverts the rename as one step", original(s) && !renamed(s), "")));
    call(v, |_| fields(&["redo"]), |s, e| e.check("redo answers OK once it started", s.reply.ok, s.reply.text()));
    v.push(until(Duration::from_secs(10), move |s, _| s.off || renamed(s)));
    v.push(checked(move |s, e| e.check("redo renames them again", renamed(s) && !original(s), "")));
    for (format, file) in [
        ("tar.gz", "pack.tar.gz"),
        ("tar.xz", "pack.tar.xz"),
        ("tar.zst", "pack.tar.zst"),
        ("tar", "pack.tar"),
        ("zip", "pack.zip"),
    ] {
        op(
            v,
            move |s| {
                let level = if format == "tar.gz" { "9" } else { "-" };
                let mut f = fields(&["op", "compress", "ask", "0", &s.a(file), format, level]);
                f.extend([s.a("bravo.txt"), s.a("golf.txt")]);
                f
            },
            move |s, e| {
                let size = std::fs::metadata(s.dir("a").join(file)).map(|m| m.len()).unwrap_or(0);
                ended(e, s, &format!("OP_COMPRESS {format} ({size} bytes)"), size > 0);
            },
        );
    }
    for (archive, into) in [("pack.zip", "b/zip"), ("pack.tar.gz", "b/tgz"), ("pack.tar.zst", "b/zst")] {
        op(
            v,
            move |s| {
                vec!["op".into(), "extract".into(), "ask".into(), "0".into(), text(&s.root.join(into)), s.a(archive)]
            },
            move |s, e| {
                let ok =
                    contains_file(&s.root.join(into), "bravo.txt") && contains_file(&s.root.join(into), "golf.txt");
                ended(e, s, &format!("OP_EXTRACT {archive}"), ok);
            },
        );
    }
    op(v, op_a("symlink", "ask", false, Some("b"), &["golf.txt"]), |s, e| {
        let link = s.dir("b").join("golf.txt").symlink_metadata().is_ok_and(|m| m.file_type().is_symlink());
        ended(e, s, "OP_SYMLINK", link);
    });
    op(v, op_a("link", "ask", false, Some("b"), &["bravo.txt"]), |s, e| {
        let made = super::fs_util::names(&s.dir("b")).iter().any(|n| n.starts_with("bravo"));
        ended(e, s, "OP_LINK", made);
    });
    op(
        v,
        |s| {
            vec![
                "op".into(),
                "attributes".into(),
                "ask".into(),
                "0".into(),
                "1".into(),
                "1000000000".into(),
                s.a("bravo.txt"),
            ]
        },
        |s, e| {
            let meta = std::fs::metadata(s.dir("a").join("bravo.txt"));
            let readonly = meta.as_ref().is_ok_and(|m| m.permissions().readonly());
            let secs = meta.and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
            ended(
                e,
                s,
                "OP_SET_ATTRIBUTES: read-only and modified time",
                readonly && secs.map(|d| d.as_secs()) == Some(1_000_000_000),
            );
        },
    );
    op(
        v,
        |s| vec!["op".into(), "attributes".into(), "ask".into(), "0".into(), "0".into(), "-".into(), s.a("bravo.txt")],
        |s, e| {
            let readonly = std::fs::metadata(s.dir("a").join("bravo.txt")).is_ok_and(|m| m.permissions().readonly());
            ended(e, s, "OP_SET_ATTRIBUTES: writable again", !readonly);
        },
    );
    trash(v);
    delete(v);
    cancel(v);
}

/// Trash, find it in the trash, restore it.
fn trash(v: &mut Vec<StepFn<State>>) {
    op(v, op_a("trash", "ask", false, None, &["dash.md"]), |s, e| ended(e, s, "OP_TRASH", !exists(s, "a/dash.md")));
    call(
        v,
        |_| fields(&["trash"]),
        |s, e| {
            // The trash keeps the original's long path; the test folder may be a short one (C:\Users\ABC~1\...).
            let folder = std::fs::canonicalize(s.dir("a")).ok();
            let original = |p: &str| {
                let p = Path::new(p);
                p.file_name() == Some("dash.md".as_ref())
                    && p.parent().and_then(|d| std::fs::canonicalize(d).ok()).is_some_and(|d| Some(d) == folder)
            };
            let found = s.reply.lines.iter().rev().find_map(|l| l.split_once('\t').filter(|(_, p)| original(p)));
            s.trash_id = found.map(|(id, _)| id.to_owned()).unwrap_or_default();
            e.check("get_trash lists the trashed file", !s.trash_id.is_empty(), format!("{} items", s.reply.value));
        },
    );
    op(
        v,
        |s| vec!["op".into(), "restore".into(), "ask".into(), "0".into(), s.trash_id.clone()],
        |s, e| {
            ended(e, s, "OP_RESTORE", exists(s, "a/dash.md"));
        },
    );
}

/// Delete permanently (confirmed), delete cancelled at the question, emptying the trash cancelled at the question.
fn delete(v: &mut Vec<StepFn<State>>) {
    v.push(send(op_a("delete", "ask", false, None, &["made"])));
    v.push(answer());
    answer_question(v, "enter");
    v.push(op_end());
    v.push(checked(|s, e| ended(e, s, "OP_DELETE after the question", !exists(s, "a/made"))));
    v.push(send(op_a("delete", "ask", false, None, &["golf.txt"])));
    v.push(answer());
    answer_question(v, "escape");
    v.push(op_end());
    v.push(checked(|s, e| {
        let ok = s.op == "cancelled" && exists(s, "a/golf.txt");
        e.check("OP_DELETE cancelled at the question", ok, s.op.clone());
    }));
    v.push(send(|_| fields(&["op", "empty-trash", "ask", "0"])));
    v.push(answer());
    answer_question(v, "escape");
    v.push(op_end());
    v.push(checked(|s, e| e.check("OP_EMPTY_TRASH cancelled at the question", s.op == "cancelled", s.op.clone())));
}

/// `cancel_operation` on a copy that waits for the user's conflict decision (so it surely still runs), and on an
/// unknown id.
fn cancel(v: &mut Vec<StepFn<State>>) {
    v.push(checked(|s, _| {
        let _ = std::fs::write(s.dir("a").join("conflict.txt"), "a");
        let _ = std::fs::write(s.dir("b").join("conflict.txt"), "b");
    }));
    v.push(send(op_a("copy", "ask", false, Some("b"), &["conflict.txt"])));
    v.push(answer());
    v.push(checked(|s, e| {
        s.pending = if s.reply.ok { s.reply.value.clone() } else { String::new() };
        e.check("OP_COPY with a conflict to decide started", s.reply.ok, s.reply.text());
    }));
    call(
        v,
        |s| vec!["cancel".into(), s.pending.clone()],
        |s, e| e.check("cancel_operation finds the running copy", s.reply.ok, s.reply.text()),
    );
    v.push(step(|s: &mut State, e: &mut Env| {
        if s.off || s.pending.is_empty() {
            return Flow::Next;
        }
        match std::fs::read_to_string(s.storage.join(format!("api-op-{}", s.pending))) {
            Ok(text) => {
                s.op = text.trim().to_owned();
                Flow::Next
            }
            Err(_) if e.wait_while(true, Duration::from_secs(10)) => Flow::Wait,
            Err(_) => Flow::Next,
        }
    }));
    v.push(checked(|s, e| {
        let kept = std::fs::read_to_string(s.dir("b").join("conflict.txt")).unwrap_or_default();
        e.check(
            "cancel_operation ends it cancelled, the target untouched",
            s.op == "cancelled" && kept == "b",
            s.op.clone(),
        );
    }));
    call(
        v,
        |_| fields(&["cancel", "987654321"]),
        |s, e| {
            e.check("cancel_operation: an unknown id is not found", !s.reply.ok, s.reply.text());
        },
    );
}

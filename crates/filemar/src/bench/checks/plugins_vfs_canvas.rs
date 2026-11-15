//! The plugins self-test's part for 26.13 with the fixture's root `memcanvas://` and its canvases: the level shows
//! the plugin's canvas view with the list it drew for the window's size, the plugin hears where it shows, its size
//! and the motion setting; a real click on a block reaches the plugin with the block's hit id and the plugin's new
//! list shows, the block is selected (Ctrl adds) and the plugin hears the selection; keys reach it unless filemar
//! has a shortcut; a transform moves without a new list; an animation's frames arrive; a list larger than filemar
//! paints is logged; the context menu of a node's block is the node's; a double click on a real folder's block
//! opens the folder and the canvas hears it is no longer shown; a canvas page of the preview pane shows around a
//! real folder.

use super::super::check::{Env, StepFn, frames};
use super::plugins::State;
use super::plugins_vfs_list::{events, go, until, vfs};
use crate::commands::Cmd;
use crate::surface::SurfaceView;
use filemar_core::chain;
use filemar_plugin_api::abi::CANVAS_PAINT_MAX;
use gpui::{Entity, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput, point, px};
use std::path::PathBuf;
use std::time::Duration;

const MAP: &str = "cv-map";

fn at(ids: &[&str]) -> PathBuf {
    PathBuf::from(chain::path("vfs", "canvas", ids))
}

fn logged(s: &State, line: &str) -> bool {
    events(s).lines().any(|l| l == line)
}

fn logged_start(s: &State, start: &str) -> bool {
    events(s).lines().any(|l| l.starts_with(start))
}

fn canvas(e: &mut Env, id: &str) -> Option<Entity<SurfaceView>> {
    e.root(|r, _, _| r.bench_surface(id)).flatten()
}

fn read<R: Default>(e: &mut Env, id: &str, f: impl FnOnce(&SurfaceView) -> R) -> R {
    let Some(view) = canvas(e, id) else { return R::default() };
    e.root(|_, _, cx| f(view.read(cx))).unwrap_or_default()
}

fn texts(e: &mut Env, id: &str) -> Vec<String> {
    read(e, id, |v| v.bench_canvas_texts().0)
}

fn shows(e: &mut Env, text: &str) -> bool {
    texts(e, MAP).iter().any(|t| t == text)
}

/// The middle of the block with the hit id `id`, in the canvas.
fn block(e: &mut Env, id: u64) -> Option<(f32, f32)> {
    read(e, MAP, |v| v.bench_canvas_point(id))
}

/// Clicks `button` on the block `id` with real mouse events, `clicks` times (2: a double click).
fn click(e: &mut Env, id: u64, button: MouseButton, clicks: usize, control: bool) {
    let Some((x, y)) = block(e, id) else { return };
    let (ox, oy) = read(e, MAP, SurfaceView::bench_canvas_origin);
    let (position, modifiers) = (point(px(ox + x), px(oy + y)), Modifiers { control, ..Modifiers::default() });
    e.input(PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button: None, modifiers }));
    for click_count in 1..=clicks {
        let down = MouseDownEvent { button, position, modifiers, click_count, first_mouse: false };
        e.input(PlatformInput::MouseDown(down));
        e.input(PlatformInput::MouseUp(MouseUpEvent { button, position, modifiers, click_count }));
    }
}

fn shown(v: &mut Vec<StepFn<State>>) {
    go(v, at(&[]));
    v.push(until(Duration::from_secs(10), |s, e| shows(e, "picked 0") && logged(s, "cv size cv-map")));
    v.push(frames(2));
    v.push(vfs(|s, e| {
        let view = e.read(|r, cx| r.bench_view_surface(cx));
        let (texts, items) = read(e, MAP, SurfaceView::bench_canvas_texts);
        e.check(
            "The level shows the plugin's canvas with the list it drew",
            view.as_deref() == Some(MAP) && texts.iter().any(|t| t == "keys ") && items > 20,
            format!("{view:?} {items} {texts:?}"),
        );
        let ok = logged(s, "cv shown cv-map")
            && logged(s, "cv visible cv-map true")
            && logged(s, "cv size cv-map")
            && logged_start(s, "cv motion ");
        e.check("The plugin hears where its canvas shows, its size and the motion setting", ok, events(s));
        let hit = block(e, 1).and_then(|(x, y)| read(e, MAP, |v| v.bench_canvas_hit(x, y)));
        let node = chain::path("vfs", "canvas", &["a"]);
        let ok = hit.as_ref().is_some_and(|(id, tip, target)| *id == 1 && tip == "Block a" && *target == node);
        e.check("A block's faces carry its hit id, tooltip and target", ok, format!("{hit:?}"));
        click(e, 1, MouseButton::Left, 1, false);
    }));
    v.push(until(Duration::from_secs(10), |s, e| shows(e, "picked 1") && logged(s, "cv selection 1 canvas:/a")));
    v.push(vfs(|s, e| {
        let ok = logged(s, "cv down Left 1 1") && logged(s, "cv up 1") && logged(s, "cv focus true");
        let ok = ok && shows(e, "picked 1");
        e.check("A click reaches the plugin with the hit id, and its new list shows", ok, events(s));
        let selected = read(e, MAP, SurfaceView::bench_canvas_selected);
        let ok = selected == [chain::path("vfs", "canvas", &["a"])];
        e.check("A click selects the item of its target, and the plugin hears it", ok, format!("{selected:?}"));
        click(e, 2, MouseButton::Left, 1, true);
    }));
    v.push(until(Duration::from_secs(10), |s, _| logged(s, "cv selection 2 canvas:/b")));
    v.push(vfs(|s, e| {
        let selected = read(e, MAP, SurfaceView::bench_canvas_selected);
        e.check("Ctrl+click adds an item to the selection", selected.len() == 2, format!("{selected:?}"));
        let _ = s;
        e.key("x");
        e.key("f5");
    }));
}

fn input(v: &mut Vec<StepFn<State>>) {
    v.push(until(Duration::from_secs(10), |s, e| shows(e, "keys x") && logged(s, "cv key x x")));
    v.push(frames(3));
    v.push(vfs(|s, e| {
        let ok = shows(e, "keys x");
        e.check("A key reaches the plugin, and its new list shows", ok, events(s));
        e.check("A key of filemar's shortcuts (F5) stays filemar's", !logged_start(s, "cv key f5"), events(s));
        s.canvas_x = block(e, 1).map_or(0.0, |(x, _)| x);
        e.key("right");
    }));
    v.push(until(Duration::from_secs(10), |s, e| {
        block(e, 1).is_some_and(|(x, _)| (x - s.canvas_x - 30.0).abs() < 0.5)
    }));
    v.push(vfs(|s, e| {
        let x = block(e, 1).map_or(0.0, |(x, _)| x);
        let ok = (x - s.canvas_x - 30.0).abs() < 0.5 && shows(e, "keys x");
        e.check("A transform moves without a new list", ok, format!("{} → {x}", s.canvas_x));
        e.key("space");
    }));
    v.push(until(Duration::from_secs(10), |_, e| shows(e, "frame 5")));
    v.push(vfs(|_, e| {
        let ok = shows(e, "frame 5");
        e.check("The frames of an animation arrive, the newest shows", ok, "");
        e.key("m");
    }));
    v.push(until(Duration::from_secs(10), |_, e| read(e, MAP, |v| v.bench_canvas_texts().1) == CANVAS_PAINT_MAX + 10));
    v.push(frames(2));
    v.push(vfs(|_, e| {
        let wanted = format!("holds {} elements", CANVAS_PAINT_MAX + 10);
        let log = e.shared().plugins.log("vfs").iter().any(|l| l.text.contains(&wanted));
        e.check("A list larger than filemar paints is cut and logged", log, wanted);
        e.key("r");
    }));
    v.push(until(Duration::from_secs(10), |_, e| shows(e, "keys xr")));
}

fn menu_and_open(v: &mut Vec<StepFn<State>>) {
    v.push(vfs(|_, e| click(e, 1, MouseButton::Right, 1, false)));
    v.push(until(Duration::from_secs(10), |_, e| !e.read(|r, cx| r.bench_open_menu(cx)).is_empty()));
    v.push(vfs(|_, e| {
        let menu = e.read(|r, cx| r.bench_open_menu(cx));
        let ok = menu.first().is_some_and(|m| m == "Open") && menu.iter().any(|m| m == "Properties");
        e.check("The context menu of a node's block is the node's", ok, format!("{menu:?}"));
        e.key("escape");
    }));
    v.push(frames(2));
    v.push(vfs(|_, e| click(e, 3, MouseButton::Left, 2, false)));
    v.push(until(Duration::from_secs(10), |s, e| e.active_path() == s.vfs_storage && e.list_loaded()));
    v.push(until(Duration::from_secs(10), |s, _| logged(s, "cv visible cv-map false")));
    v.push(vfs(|s, e| {
        e.check("A double click on a real folder's block opens the folder", e.active_path() == s.vfs_storage, "");
        e.check("The canvas hears it no longer shows in the window", logged(s, "cv visible cv-map false"), events(s));
        let preview = e.shared().settings.show_preview;
        s.surface_preview = preview;
        if !preview {
            e.run(Cmd::PreviewPane);
        }
    }));
    v.push(frames(2));
    v.push(vfs(|_, e| {
        let pages = e.read(|r, cx| r.bench_surface_places(cx)).1;
        let index = pages.iter().position(|p| p == "cv-mini").map_or(0, |at| at + 1);
        e.root(|r, _, cx| r.bench_pick_page(index, cx));
    }));
    v.push(until(Duration::from_secs(10), |_, e| texts(e, "cv-mini").iter().any(|t| t == "mini")));
    v.push(vfs(|s, e| {
        let mini = texts(e, "cv-mini");
        e.check("A canvas page of the preview pane shows around a real folder", mini == ["mini"], format!("{mini:?}"));
        e.root(|r, _, cx| r.bench_pick_page(0, cx));
        if !s.surface_preview {
            e.run(Cmd::PreviewPane);
        }
    }));
}

pub fn steps(v: &mut Vec<StepFn<State>>) {
    shown(v);
    input(v);
    menu_and_open(v);
}

//! The UI side of the tab exchange with other filemar processes (`peers.rs`): answering their requests (windows,
//! hovering tabs, tabs given to this process) and handing tabs of this process to one of their windows.

use super::Runner;
use super::peers::{PeerAnswer, PeerEvent, PeerRequest};
use crate::window_list::PeerWindow;
use crate::window_list::{TabBundle, Windows};
use crate::windows;
use gpui::{App, Pixels, point, px};

pub(super) fn on_peer(event: PeerEvent, cx: &mut App) {
    match event {
        PeerEvent::Request(request, reply) => {
            let answer = answer(request, cx);
            let _ = reply.send(answer);
        }
        PeerEvent::Windows(list) => {
            let Some(peers) = cx.global_mut::<Runner>().peers.as_mut() else { return };
            if peers.windows != list {
                peers.windows = list;
                cx.refresh_windows();
            }
        }
        PeerEvent::Delivered => {
            given(cx);
            // The tabs of the last window arrived: the process may end now.
            super::last_window_gone(cx);
        }
        PeerEvent::Undelivered(bundle) => {
            windows::open_bundle(bundle, None, None, cx);
            given(cx);
        }
    }
}

/// One of the tab bundles given to another process arrived or came back.
fn given(cx: &mut App) {
    if let Some(peers) = cx.global_mut::<Runner>().peers.as_mut() {
        peers.giving = peers.giving.saturating_sub(1);
    }
}

fn answer(request: PeerRequest, cx: &mut App) -> PeerAnswer {
    match request {
        PeerRequest::Windows => PeerAnswer::Windows(own_windows(cx)),
        PeerRequest::Changed => {
            super::refresh_peers(cx);
            PeerAnswer::Done
        }
        PeerRequest::Hover { at, count } => {
            let target = at.and_then(|(x, y)| Windows::get(cx).window_at(point(px(x), px(y)), ""));
            set_hover(target.and_then(|(handle, x)| Some((windows::root(handle)?, x, count))), cx);
            PeerAnswer::Done
        }
        PeerRequest::Take { window, ids, from, to, x } => {
            if let Some(handle) = Windows::get(cx).handle_of(&window).and_then(windows::root) {
                let to = format!("{from}/{to}");
                cx.defer(move |cx| {
                    let _ = handle.update(cx, |root, window, cx| root.give_tabs_to(ids, &to, Some(x), window, cx));
                });
            }
            PeerAnswer::Done
        }
        PeerRequest::Group { window, cmd } => {
            crate::app::group_host::apply_local(&window, cmd, cx);
            PeerAnswer::Done
        }
        PeerRequest::Give { bundle, window, at, x } => {
            set_hover(None, cx);
            let under = at.and_then(|(x, y)| Windows::get(cx).window_at(point(px(x), px(y)), ""));
            let under = under.and_then(|(h, x)| Some((windows::root(h)?, x)));
            let named = window.and_then(|w| {
                let id = w.split_once('/').map_or(w.as_str(), |(_, id)| id);
                Windows::get(cx).handle_of(id).and_then(windows::root)
            });
            match (under, named) {
                (Some((handle, x)), _) => windows::open::give_tabs(handle, bundle, Some(x), cx),
                (None, Some(handle)) => windows::open::give_tabs(handle, bundle, x, cx),
                (None, None) => {
                    let at = at.map(|(x, y)| point(px(x - 80.0), px(y - 16.0)));
                    windows::open_bundle(bundle, None, at, cx);
                }
            }
            PeerAnswer::Done
        }
    }
}

/// This process' windows for another process, most recently focused last.
fn own_windows(cx: &App) -> Vec<PeerWindow> {
    let pid = std::process::id();
    let w = Windows::get(cx);
    let list = w.focus_order.iter().filter_map(|id| w.list.iter().find(|i| &i.id == id));
    list.map(|info| {
        let b = info.bounds;
        // Wayland does not tell window positions (the origin stays zero).
        let known = b.origin.x != Pixels::ZERO || b.origin.y != Pixels::ZERO;
        let rect = known.then(|| {
            let v = |p: Pixels| f32::from(p).round() as i32;
            [v(b.origin.x), v(b.origin.y), v(b.size.width), v(b.size.height)]
        });
        PeerWindow {
            pid,
            id: info.id.clone(),
            title: info.title.clone(),
            rect,
            tabs: info.tabs,
            groups: info.groups.clone(),
        }
    })
    .collect()
}

/// Moves the gap for tabs dragged in from another process to `hover` (window, x, count).
fn set_hover(hover: Option<(gpui::WindowHandle<crate::app::Root>, f32, usize)>, cx: &mut App) {
    let new = hover.map(|(handle, ..)| handle);
    let old = std::mem::replace(&mut cx.global_mut::<Runner>().peer_hover, new);
    if let Some(old) = old.filter(|old| Some(*old) != new) {
        let _ = old.update(cx, |root, _, cx| root.tab_hover(None, cx));
    }
    if let Some((handle, x, count)) = hover {
        let _ = handle.update(cx, |root, _, cx| root.tab_hover(Some((x, count)), cx));
    }
}

/// The other processes' window under screen point `p` (logical pixels; the most recently focused one first).
pub(crate) fn peer_at(p: (f32, f32), cx: &App) -> Option<u32> {
    super::peer_windows(cx).iter().rev().find(|w| w.contains(p)).map(|w| w.pid)
}

/// A tab drag of this process hovers at screen point `screen` outside its windows: the window of another process
/// under it shows the gap (the previous one hides it).
pub(crate) fn hover_peer(screen: Option<(f32, f32)>, count: usize, cx: &mut App) {
    let target = screen.and_then(|p| peer_at(p, cx));
    let Some(peers) =
        cx.try_global::<Runner>().is_some().then(|| cx.global_mut::<Runner>()).and_then(|r| r.peers.as_mut())
    else {
        return;
    };
    if let Some(old) = peers.hover.filter(|old| Some(*old) != target) {
        peers.send(old, PeerRequest::Hover { at: None, count });
    }
    peers.hover = target;
    if let (Some(pid), Some(at)) = (target, screen) {
        peers.send(pid, PeerRequest::Hover { at: Some(at), count });
    }
}

/// Tabs dropped at screen point `p`: given to the other process' window there. Returns them when there is none.
pub(crate) fn drop_on_peer(p: Option<(f32, f32)>, bundle: TabBundle, cx: &mut App) -> Option<TabBundle> {
    let Some((pid, p)) = p.and_then(|p| Some((peer_at(p, cx)?, p))) else { return Some(bundle) };
    if cx.global::<Runner>().peers.is_none() {
        return Some(bundle);
    }
    crate::terminal::end_parked(&bundle.tabs, cx);
    let Some(peers) = cx.global_mut::<Runner>().peers.as_mut() else { return Some(bundle) };
    peers.hover = None;
    peers.give(pid, PeerRequest::Give { bundle, window: None, at: Some(p), x: None });
    None
}

/// Tabs for window `window` (`<pid>/<session id>`) of another process (a "Move to window" menu, or a drop at its x
/// `x`). Returns them when no process has it.
pub(crate) fn give_to_peer(window: &str, bundle: TabBundle, x: Option<f32>, cx: &mut App) -> Option<TabBundle> {
    let Some(pid) = peer_of(window, cx) else { return Some(bundle) };
    if cx.global::<Runner>().peers.is_none() {
        return Some(bundle);
    }
    crate::terminal::end_parked(&bundle.tabs, cx);
    let Some(peers) = cx.global_mut::<Runner>().peers.as_mut() else { return Some(bundle) };
    peers.give(pid, PeerRequest::Give { bundle, window: Some(window.to_owned()), at: None, x });
    None
}

/// The process of window `window` (`<pid>/<session id>`): a known window of another process, or one whose process
/// asked for tabs (it may not be in the list yet).
pub(crate) fn peer_of(window: &str, cx: &App) -> Option<u32> {
    let known = super::peer_windows(cx).iter().find(|w| w.id == window).map(|w| w.pid);
    known.or_else(|| window.split_once('/').and_then(|(pid, _)| pid.parse().ok()).filter(|&p| p != std::process::id()))
}

/// A change of a group of window `window` (`<pid>/<session id>`) of another process, from the settings' tab groups
/// page. Window ids in `cmd` are turned into that process' ones (its own windows without the process id, this
/// process' windows with it).
pub(crate) fn group_cmd_to_peer(window: &str, cmd: crate::prefs::groups::GroupCmd, cx: &App) {
    use crate::prefs::groups::GroupCmd;
    let Some(pid) = peer_of(window, cx) else { return };
    let Some(peers) = Runner::try_get(cx).and_then(|r| r.peers.as_ref()) else { return };
    let own = format!("{pid}/");
    let local = |id: &str| id.strip_prefix(&own).map(str::to_owned);
    let cmd = match cmd {
        GroupCmd::MoveToWindow(g, target) => {
            let target = local(&target).unwrap_or_else(|| match peer_of(&target, cx) {
                Some(_) => target,
                None => format!("{}/{target}", std::process::id()),
            });
            GroupCmd::MoveToWindow(g, target)
        }
        other => other,
    };
    let window = local(window).unwrap_or_else(|| window.to_owned());
    peers.send(pid, PeerRequest::Group { window, cmd });
}

/// Tabs `ids` of window `window` in process `pid` were dropped on this process' window `to` at its x `x`: that
/// process is asked to give them.
pub(crate) fn take_from_peer(pid: u32, window: String, ids: Vec<u64>, to: String, x: f32, cx: &App) {
    if let Some(peers) = Runner::try_get(cx).and_then(|r| r.peers.as_ref()) {
        peers.send(pid, PeerRequest::Take { window, ids, from: std::process::id(), to, x });
    }
}

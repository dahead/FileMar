//! The UI side of the tab exchange with other filemar processes (`peers.rs`): answering their requests (windows,
//! hovering tabs, tabs given to this process) and handing tabs of this process to one of their windows.

use super::Runner;
use super::peers::{PeerAnswer, PeerEvent, PeerRequest, PeerWindow};
use crate::windows::{self, TabBundle, Windows};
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
        PeerEvent::Undelivered(bundle) => windows::open_bundle(bundle, None, None, cx),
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
            set_hover(target.map(|(handle, x)| (handle, x, count)), cx);
            PeerAnswer::Done
        }
        PeerRequest::Give { bundle, window, at } => {
            set_hover(None, cx);
            let under = at.and_then(|(x, y)| Windows::get(cx).window_at(point(px(x), px(y)), ""));
            let named = window.and_then(|w| {
                let id = w.split_once('/').map_or(w.as_str(), |(_, id)| id);
                Windows::get(cx).handle_of(id)
            });
            match (under, named) {
                (Some((handle, x)), _) => windows::open::give_tabs(handle, bundle, Some(x), cx),
                (None, Some(handle)) => windows::open::give_tabs(handle, bundle, None, cx),
                (None, None) => {
                    let at = at.map(|(x, y)| point(px(x - 80.0), px(y - 16.0)));
                    windows::open_bundle(bundle, None, at, cx);
                }
            }
            PeerAnswer::Done
        }
        PeerRequest::TakeDragged => PeerAnswer::Taken(None),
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
        PeerWindow { pid, id: info.id.clone(), title: info.title.clone(), rect }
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
pub fn peer_at(p: (f32, f32), cx: &App) -> Option<u32> {
    super::peer_windows(cx).iter().rev().find(|w| w.contains(p)).map(|w| w.pid)
}

/// A tab drag of this process hovers at screen point `screen` outside its windows: the window of another process
/// under it shows the gap (the previous one hides it).
pub fn hover_peer(screen: Option<(f32, f32)>, count: usize, cx: &mut App) {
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
pub fn drop_on_peer(p: Option<(f32, f32)>, bundle: TabBundle, cx: &mut App) -> Option<TabBundle> {
    let Some((pid, p)) = p.and_then(|p| Some((peer_at(p, cx)?, p))) else { return Some(bundle) };
    let Some(peers) = cx.global_mut::<Runner>().peers.as_mut() else { return Some(bundle) };
    peers.hover = None;
    peers.send(pid, PeerRequest::Give { bundle, window: None, at: Some(p) });
    None
}

/// Tabs for window `window` of another process (a "Move to window" menu). Returns them when no process has it.
pub fn give_to_peer(window: &str, bundle: TabBundle, cx: &mut App) -> Option<TabBundle> {
    let Some(pid) = super::peer_windows(cx).iter().find(|w| w.id == window).map(|w| w.pid) else {
        return Some(bundle);
    };
    let Some(peers) = cx.global::<Runner>().peers.as_ref() else { return Some(bundle) };
    peers.send(pid, PeerRequest::Give { bundle, window: Some(window.to_owned()), at: None });
    None
}

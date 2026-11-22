//! Pointer lock for relative mouse input (first-person mouse look).
//!
//! The pointer device is grabbed with XInput 2 for the locked window, with an invisible
//! cursor, so buttons and the wheel keep arriving there as ordinary XI2 events. Relative
//! motion comes from XI2 raw motion selected on the root window: raw events carry the device
//! deltas, so they never stop at a screen edge. After each one the pointer is warped back to
//! the lock point, which keeps it (invisibly) where it was locked: hot corners and other
//! windows never see it, and buttons report that position.

use gpui::{Pixels, Point, PointerMotionEvent, point, px};
use gpui_util::ResultExt as _;
use x11rb::{
    connection::Connection as _,
    protocol::{
        xinput::{self, ConnectionExt as _},
        xproto::{self, ConnectionExt as _},
    },
};

use super::{X11ClientState, XINPUT_ALL_DEVICE_GROUPS, check_reply, get_reply};

pub(crate) struct PointerLock {
    pub(crate) window: xproto::Window,
    device: xinput::DeviceId,
    /// The lock point in window coordinates (device pixels).
    x: i16,
    y: i16,
}

impl X11ClientState {
    /// Grabs the pointer for `x_window`, which must have the keyboard focus. Returns false,
    /// changing nothing, when the X server refuses the grab.
    pub(crate) fn lock_pointer(&mut self, x_window: xproto::Window) -> bool {
        if let Some(lock) = &self.pointer_lock {
            return lock.window == x_window;
        }
        if self.keyboard_focused_window != Some(x_window) {
            return false;
        }
        let Some(cursor) = self.get_or_create_invisible_cursor() else {
            return false;
        };
        let xcb = self.xcb_connection.clone();
        let Some(pointer) = get_reply(
            || "X11 QueryPointer for pointer lock failed.",
            xcb.query_pointer(x_window),
        )
        .log_err() else {
            return false;
        };
        let Some(client_pointer) = get_reply(
            || "XInput XIGetClientPointer failed.",
            xcb.xinput_xi_get_client_pointer(x_window),
        )
        .log_err() else {
            return false;
        };
        let device = client_pointer.deviceid;
        let mask = xinput::XIEventMask::BUTTON_PRESS
            | xinput::XIEventMask::BUTTON_RELEASE
            | xinput::XIEventMask::MOTION;
        let grabbed = get_reply(
            || "XInput XIGrabDevice for pointer lock failed.",
            xcb.xinput_xi_grab_device(
                x_window,
                x11rb::CURRENT_TIME,
                cursor,
                device,
                xproto::GrabMode::ASYNC,
                xproto::GrabMode::ASYNC,
                xinput::GrabOwner::NO_OWNER,
                &[mask.into()],
            ),
        )
        .log_err()
        .is_some_and(|reply| reply.status == xproto::GrabStatus::SUCCESS);
        if !grabbed {
            return false;
        }
        if !self.select_raw_motion(true) {
            xcb.xinput_xi_ungrab_device(x11rb::CURRENT_TIME, device)
                .log_err();
            xcb.flush().log_err();
            return false;
        }
        self.pointer_lock = Some(PointerLock {
            window: x_window,
            device,
            x: pointer.win_x,
            y: pointer.win_y,
        });
        xcb.flush().log_err();
        true
    }

    /// Releases the pointer lock, if any, and leaves the pointer at the lock point.
    pub(crate) fn unlock_pointer(&mut self) {
        let Some(lock) = self.pointer_lock.take() else {
            return;
        };
        self.select_raw_motion(false);
        let xcb = &self.xcb_connection;
        xcb.xinput_xi_ungrab_device(x11rb::CURRENT_TIME, lock.device)
            .log_err();
        xcb.warp_pointer(x11rb::NONE, lock.window, 0, 0, 0, 0, lock.x, lock.y)
            .log_err();
        xcb.flush().log_err();
    }

    /// The lock point in logical pixels while the pointer of `x_window` is locked: positions of
    /// button and wheel events, which stay where the pointer was locked.
    pub(crate) fn locked_position(&self, x_window: xproto::Window) -> Option<Point<Pixels>> {
        let lock = self
            .pointer_lock
            .as_ref()
            .filter(|lock| lock.window == x_window)?;
        Some(point(
            px(lock.x as f32 / self.scale_factor),
            px(lock.y as f32 / self.scale_factor),
        ))
    }

    /// Turns a raw motion event into a pointer motion event for the locked window, and warps
    /// the pointer back to the lock point.
    pub(crate) fn raw_pointer_motion(
        &mut self,
        event: &xinput::RawMotionEvent,
    ) -> Option<(xproto::Window, PointerMotionEvent)> {
        let lock = self.pointer_lock.as_ref()?;
        // Axes 0 and 1 are x and y; `axisvalues` lists the values of the axes set in the mask.
        let axes = event.valuator_mask.first().copied().unwrap_or(0);
        let mut values = event
            .axisvalues
            .iter()
            .map(|value| value.integral as f32 + value.frac as f32 / (u32::MAX as f32 + 1.0));
        let dx = if axes & 1 != 0 { values.next()? } else { 0.0 };
        let dy = if axes & 2 != 0 { values.next()? } else { 0.0 };
        if dx == 0.0 && dy == 0.0 {
            return None;
        }
        self.xcb_connection
            .warp_pointer(x11rb::NONE, lock.window, 0, 0, 0, 0, lock.x, lock.y)
            .log_err();
        self.xcb_connection.flush().log_err();
        let event = PointerMotionEvent {
            delta: point(px(dx / self.scale_factor), px(dy / self.scale_factor)),
            modifiers: self.modifiers,
        };
        Some((lock.window, event))
    }

    fn select_raw_motion(&self, enabled: bool) -> bool {
        let root = self.xcb_connection.setup().roots[self.x_root_index].root;
        let mask = if enabled {
            xinput::XIEventMask::RAW_MOTION
        } else {
            xinput::XIEventMask::from(0u32)
        };
        check_reply(
            || "XInput XISelectEvents for raw motion failed.",
            self.xcb_connection.xinput_xi_select_events(
                root,
                &[xinput::EventMask {
                    deviceid: XINPUT_ALL_DEVICE_GROUPS,
                    mask: vec![mask],
                }],
            ),
        )
        .log_err()
        .is_some()
    }
}

//! Registry, seat and pointer: binds what drag & drop needs and tracks the button-press serial `start_drag` needs.
//! A client may hold several `wl_pointer`s of one seat; ours receives the same events as winit's.

use super::state::{Dispatcher, lock};
use wayland_client::protocol::wl_data_device_manager::WlDataDeviceManager;
use wayland_client::protocol::wl_pointer::{self, ButtonState, WlPointer};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_seat::{self, Capability, WlSeat};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum, delegate_noop};

/// `BTN_LEFT` from `linux/input-event-codes.h`.
const BTN_LEFT: u32 = 0x110;

impl Dispatch<WlRegistry, ()> for Dispatcher {
    fn event(
        state: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        let wl_registry::Event::Global { name, interface, version } = event else { return };
        let mut g = lock(&state.shared.inner);
        match interface.as_str() {
            "wl_seat" if g.seat.is_none() => g.seat = Some(registry.bind(name, version.min(5), qh, ())),
            "wl_data_device_manager" if g.manager.is_none() => {
                g.manager = Some(registry.bind(name, version.min(3), qh, ()));
            }
            _ => return,
        }
        if g.device.is_none()
            && let (Some(manager), Some(seat)) = (&g.manager, &g.seat)
        {
            g.device = Some(manager.get_data_device(seat, qh, ()));
        }
    }
}

impl Dispatch<WlSeat, ()> for Dispatcher {
    fn event(state: &mut Self, seat: &WlSeat, event: wl_seat::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        let wl_seat::Event::Capabilities { capabilities: WEnum::Value(caps) } = event else { return };
        let mut g = lock(&state.shared.inner);
        let has_pointer = caps.contains(Capability::Pointer);
        if has_pointer && g.pointer.is_none() {
            g.pointer = Some(seat.get_pointer(qh, ()));
        } else if !has_pointer && let Some(pointer) = g.pointer.take() {
            if pointer.version() >= 3 {
                pointer.release();
            }
            g.pointer_surface = None;
            g.press = None;
        }
    }
}

impl Dispatch<WlPointer, ()> for Dispatcher {
    fn event(state: &mut Self, _: &WlPointer, event: wl_pointer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        let mut g = lock(&state.shared.inner);
        match event {
            wl_pointer::Event::Enter { surface, .. } => g.pointer_surface = Some(surface.id()),
            wl_pointer::Event::Leave { .. } => {
                g.pointer_surface = None;
                g.press = None;
            }
            wl_pointer::Event::Button { serial, button: BTN_LEFT, state, .. } => {
                g.press = match state {
                    WEnum::Value(ButtonState::Pressed) => g.pointer_surface.clone().map(|s| (s, serial)),
                    _ => None,
                };
            }
            _ => {}
        }
    }
}

delegate_noop!(Dispatcher: ignore WlDataDeviceManager);

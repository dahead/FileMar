//! Virtual pointer for a headless wlroots compositor: `vpointer W H cmd...` with cmds
//! `move X Y`, `down|up|click left|right|middle|back|forward`, `wheel N`, `sleep MS`.
use std::time::{Duration, Instant};
use wayland_client::protocol::{wl_pointer, wl_registry, wl_seat};
use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols_wlr::virtual_pointer::v1::client::{
    zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1, zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1,
};

#[derive(Default)]
struct S {
    seat: Option<wl_seat::WlSeat>,
    mgr: Option<ZwlrVirtualPointerManagerV1>,
}

impl Dispatch<wl_registry::WlRegistry, ()> for S {
    fn event(s: &mut S, r: &wl_registry::WlRegistry, e: wl_registry::Event, _: &(), _: &Connection, qh: &QueueHandle<S>) {
        if let wl_registry::Event::Global { name, interface, .. } = e {
            match interface.as_str() {
                "wl_seat" => s.seat = Some(r.bind(name, 1, qh, ())),
                "zwlr_virtual_pointer_manager_v1" => s.mgr = Some(r.bind(name, 1, qh, ())),
                _ => {}
            }
        }
    }
}
macro_rules! noop { ($($t:ty),*) => { $(impl Dispatch<$t, ()> for S {
    fn event(_: &mut S, _: &$t, _: <$t as wayland_client::Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<S>) {}
})* } }
noop!(wl_seat::WlSeat, ZwlrVirtualPointerManagerV1, ZwlrVirtualPointerV1);

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (w, h): (u32, u32) = (args[0].parse().unwrap(), args[1].parse().unwrap());
    let conn = Connection::connect_to_env().expect("wayland");
    let mut q = conn.new_event_queue();
    let qh = q.handle();
    conn.display().get_registry(&qh, ());
    let mut s = S::default();
    q.roundtrip(&mut s).unwrap();
    let p = s.mgr.as_ref().expect("no virtual pointer manager").create_virtual_pointer(s.seat.as_ref(), &qh, ());
    q.roundtrip(&mut s).unwrap();
    // Let clients see the new pointer capability and bind wl_pointer.
    std::thread::sleep(Duration::from_millis(400));
    let t0 = Instant::now();
    let now = || t0.elapsed().as_millis() as u32;
    let btn = |b: &str| match b {
        "right" => 0x111,
        "middle" => 0x112,
        "back" => 0x113,
        "forward" => 0x114,
        _ => 0x110,
    };
    let mut i = 2;
    while i < args.len() {
        match args[i].as_str() {
            "move" => {
                p.motion_absolute(now(), args[i + 1].parse().unwrap(), args[i + 2].parse().unwrap(), w, h);
                p.frame();
                i += 3;
            }
            "down" | "up" | "click" => {
                let b = btn(&args[i + 1]);
                if args[i] != "up" {
                    p.button(now(), b, wl_pointer::ButtonState::Pressed);
                    p.frame();
                    conn.flush().unwrap();
                    std::thread::sleep(Duration::from_millis(40));
                }
                if args[i] != "down" {
                    p.button(now(), b, wl_pointer::ButtonState::Released);
                    p.frame();
                }
                i += 2;
            }
            "wheel" => {
                let n: f64 = args[i + 1].parse().unwrap();
                // A mouse wheel: source and notches, so clients see line steps (not touchpad pixels).
                p.axis_source(wl_pointer::AxisSource::Wheel);
                p.axis_discrete(now(), wl_pointer::Axis::VerticalScroll, n * 15.0, n as i32);
                p.frame();
                i += 2;
            }
            "sleep" => {
                conn.flush().unwrap();
                std::thread::sleep(Duration::from_millis(args[i + 1].parse().unwrap()));
                i += 2;
            }
            other => panic!("unknown command {other}"),
        }
        conn.flush().unwrap();
        std::thread::sleep(Duration::from_millis(30));
        q.roundtrip(&mut s).unwrap();
    }
    std::thread::sleep(Duration::from_millis(150));
    p.destroy();
    q.roundtrip(&mut s).unwrap();
}

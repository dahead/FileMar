//! API 0.9's canvases through the runtime: a canvas surface reaches filemar, a display list goes to filemar as the
//! SDK's type with its colors, groups and hits read back, what a list cannot hold is refused, transforms and images
//! go to filemar, and the canvas's events reach the plugin with their kinds.

use super::api_tests::{Live, actions, logs};
use super::*;
use crate::protocol::{Action, CanvasEvent, CanvasInput, Contribution, Event, Invocation, LoadSpec, SurfaceContent};
use filemar_plugin_api::abi::{self, FmHostApi, FmPluginApi, FmStatus};
use filemar_plugin_api::canvas::{
    DisplayList, Element, Hit, Line, Paint, Point, Polygon, Rect, Rectangle, Text, ThemeColor,
};
use filemar_plugin_api::{
    CanvasSurface, Color, Event as SdkEvent, Host, Image, Plugin, Surface, SurfaceContent as Content, SurfacePlace,
    SurfaceTargets,
};
use std::path::Path;

struct Canvases {
    host: Host,
}

/// The list the plugin presents: a transform around a rectangle with a hit, a line and a text, then a polygon
/// in a color of its own.
fn scene() -> DisplayList {
    let mut list = DisplayList { background: ThemeColor::Background.into(), ..DisplayList::default() };
    list.transform("view", 5.0, 6.0, 2.0, |list| {
        let block = Rectangle {
            rect: Rect::new(0.0, 0.0, 10.0, 10.0),
            fill: Color::rgb(0xFF0000).into(),
            ..Rectangle::default()
        };
        list.push_hit(block, Hit { id: 7, target: "/tmp/x".into(), tooltip: "Block".into() });
        let line = Line { points: vec![Point { x: 0.0, y: 0.0 }, Point { x: 3.0, y: 4.0 }], ..Line::default() };
        list.push(line);
        list.opacity(0.5, |list| list.push(Text { text: "hi\nthere".into(), ..Text::centered() }));
    });
    let corners = [(0.0, 0.0), (4.0, 0.0), (2.0, 3.0)].map(|(x, y)| Point { x, y }).to_vec();
    list.push(Polygon { points: corners, fill: Color::themed(0x00FF00, 0x003300).into(), ..Polygon::default() });
    list
}

impl Plugin for Canvases {
    fn load(host: Host) -> Result<Self, String> {
        let canvas = Surface {
            id: "map",
            title: "Map",
            icon: "",
            place: SurfacePlace::View,
            content: Content::Canvas(CanvasSurface { hover: true }),
            targets: SurfaceTargets { folders: true, roots: false },
        };
        host.register_surface(&canvas).map_err(|e| e.to_string())?;
        Ok(Canvases { host })
    }

    fn invoke(&mut self, invocation: &filemar_plugin_api::Invocation<'_>) -> Result<(), String> {
        let h = self.host;
        let mut grouped_too_far = DisplayList::default();
        grouped_too_far.push(Element::Opacity(filemar_plugin_api::canvas::Opacity { opacity: 1.0, count: 3 }));
        grouped_too_far.push(Rectangle::default());
        let mut short_line = DisplayList::default();
        short_line.push(Line { points: vec![Point::default()], ..Line::default() });
        let mut unknown_icon = DisplayList::default();
        unknown_icon.push(filemar_plugin_api::canvas::Icon { rect: Rect::default(), icon: "nope".into() });
        let image = Image { width: 2, height: 1, rgba: vec![255; 8] };
        let results = [
            h.canvas_present("map", None, &scene()),
            h.canvas_transform("map", Some("w1"), "view", (1.0, 2.0), 3.0),
            h.canvas_image("map", "frame", Some(&image)),
            h.canvas_image("map", "frame", None),
            // Refused: a group past the list's end, a line of one point, an icon not registered, no such canvas, a
            // scale of 0.
            h.canvas_present("map", None, &grouped_too_far),
            h.canvas_present("map", None, &short_line),
            h.canvas_present("map", None, &unknown_icon),
            h.canvas_present("nope", None, &scene()),
            h.canvas_transform("map", None, "view", (0.0, 0.0), 0.0),
        ];
        match invocation.command() {
            "draw" => h.info(&format!("{:?}", results.map(|r| r.err().map(|e| e.0)))),
            other => return Err(format!("unknown {other}")),
        }
        Ok(())
    }

    fn event(&mut self, event: &SdkEvent<'_>) {
        let h = self.host;
        match event {
            SdkEvent::CanvasPointerDown { surface, window, at, button, clicks, modifiers, hit } => h.info(&format!(
                "down {surface} {window} {},{} {button:?} {clicks} {} {hit}",
                at.x, at.y, modifiers.control
            )),
            SdkEvent::CanvasPointerMove { at, buttons, hit, .. } => {
                h.info(&format!("move {},{} {} {hit}", at.x, at.y, buttons.none()));
            }
            SdkEvent::CanvasWheel { dy, .. } => h.info(&format!("wheel {dy}")),
            SdkEvent::CanvasKeyDown { key, text, .. } => h.info(&format!("key {key} {text}")),
            SdkEvent::CanvasKeyUp { key, .. } => h.info(&format!("up {key}")),
            SdkEvent::CanvasSize { width, height, scale, .. } => h.info(&format!("size {width}x{height}@{scale}")),
            SdkEvent::CanvasVisibility { visible, .. } => h.info(&format!("visible {visible}")),
            SdkEvent::CanvasMotion { reduced, .. } => h.info(&format!("reduced {reduced}")),
            _ => {}
        }
    }
}

unsafe extern "C" fn canvases_init(host: *const FmHostApi) -> *const FmPluginApi {
    // SAFETY: forwarded from the host.
    unsafe { filemar_plugin_api::__private::init::<Canvases>(host) }
}

/// The linked test plugin of this file, by library name: "canvases".
pub(super) fn linked(path: &Path) -> Option<Module> {
    (path.to_str()? == "canvases").then(|| Module::linked(canvases_init))
}

fn start(live: &Live, storage: &Path) -> Vec<FromHost> {
    let ToHost::Load(spec) = super::tests::load(1, "canvases", storage) else { unreachable!() };
    live.send(&ToHost::Load(LoadSpec { plugin: 1, api_minor: abi::API_MINOR, ..spec }));
    let loaded = live.until(|m| matches!(m, FromHost::Loaded { .. }));
    assert!(loaded.contains(&FromHost::Loaded { plugin: 1, result: Ok(()) }), "{loaded:?}");
    loaded
}

#[test]
fn display_lists_transforms_and_images_go_to_filemar_and_bad_lists_are_refused() {
    let (storage, live) = (tempfile::tempdir().unwrap(), Live::start());
    let sent = start(&live, storage.path());
    let canvas = sent.iter().find_map(|m| match m {
        FromHost::Contribute { contribution: Contribution::Surface(s), .. } => Some(s),
        _ => None,
    });
    assert_eq!(canvas.map(|s| &s.content), Some(&SurfaceContent::Canvas { hover: true }));
    live.send(&ToHost::Invoke {
        call: 2,
        plugin: 1,
        invocation: Invocation { command: "draw".into(), ..Invocation::default() },
    });
    let sent = live.until(|m| matches!(m, FromHost::Done { call: 2, .. }));
    let (invalid, missing) = (Some(FmStatus::INVALID_ARGUMENT), Some(FmStatus::NOT_FOUND));
    let want = [None, None, None, None, invalid, invalid, missing, missing, invalid];
    assert_eq!(logs(&sent), [format!("{want:?}")]);
    let acts = actions(&sent);
    assert_eq!(acts.len(), 4, "{acts:?}");
    let Action::CanvasPresent { surface, window, list } = acts[0] else { panic!("{:?}", acts[0]) };
    assert_eq!((surface.as_str(), window.as_str()), ("map", ""));
    let mut want = scene();
    // One line of text arrives; the color of the polygon is read back as it was given.
    if let Element::Text(t) = &mut want.items[4].element {
        t.text = "hi".into();
    }
    assert_eq!(**list, want);
    assert_eq!(list.background, Paint::Theme(ThemeColor::Background));
    assert!(matches!(
        acts[1],
        Action::CanvasTransform { window, transform, dx, scale, .. } if window == "w1" && transform == "view" && *dx == 1.0 && *scale == 3.0
    ));
    assert!(
        matches!(acts[2], Action::CanvasImage { image, pixels: Some(p), .. } if image == "frame" && p.width == 2 && p.rgba.0.len() == 8)
    );
    assert!(matches!(acts[3], Action::CanvasImage { pixels: None, .. }));
}

#[test]
fn canvas_events_reach_the_plugin_with_their_kinds() {
    let (storage, live) = (tempfile::tempdir().unwrap(), Live::start());
    start(&live, storage.path());
    let canvas = |input| Event::Canvas(CanvasEvent { surface: "map".into(), window: "w1".into(), input });
    let events = [
        canvas(CanvasInput::PointerDown {
            x: 1.5,
            y: 2.0,
            button: abi::BUTTON_RIGHT,
            clicks: 2,
            modifiers: abi::MODIFIER_CONTROL,
            hit: 7,
        }),
        canvas(CanvasInput::PointerMove { x: 3.0, y: 4.0, buttons: 0, modifiers: 0, hit: 0 }),
        canvas(CanvasInput::Wheel { x: 0.0, y: 0.0, dx: 0.0, dy: -40.0, modifiers: 0, hit: 0 }),
        canvas(CanvasInput::KeyDown {
            key: "a".into(),
            text: "A".into(),
            modifiers: abi::MODIFIER_SHIFT,
            repeat: false,
        }),
        canvas(CanvasInput::KeyUp { key: "a".into(), modifiers: 0 }),
        canvas(CanvasInput::Size { width: 640.0, height: 480.0, scale: 2.0 }),
        canvas(CanvasInput::Visibility(false)),
        canvas(CanvasInput::Motion(true)),
    ];
    assert!(events.iter().all(Event::always), "canvas events need no subscription");
    let mut seen = Vec::new();
    for (i, event) in events.into_iter().enumerate() {
        let call = 10 + i as u64;
        live.send(&ToHost::Event { call, plugin: 1, event });
        seen.extend(live.until(|m| matches!(m, FromHost::Done { call: c, .. } if *c == call)));
    }
    assert_eq!(
        logs(&seen),
        [
            "down map w1 1.5,2 Right 2 true 7",
            "move 3,4 true 0",
            "wheel -40",
            "key a A",
            "up a",
            "size 640x480@2",
            "visible false",
            "reduced true",
        ]
    );
}

#[test]
fn canvas_kinds_are_no_flags_and_differ_from_every_flag() {
    for kind in abi::EVENT_CANVAS_KINDS {
        assert!(!kind.is_power_of_two() && kind & abi::EVENT_SUBSCRIBED == 0, "{kind:#x}");
    }
}

//! 26.13: canvases – the root `canvas` with the scheme `memcanvas` and the separator `/`:
//!
//! - node types `cv-root` and `cv-block`; the top holds the blocks `a`, `b` and `c`; the profile `cv-level`
//!   (described by the top) names the canvas view `cv-map` and no view of filemar's;
//! - surfaces: `cv-map` (a view of the plugin's roots that hears the pointer hover) draws a small scene in the way
//!   of a 3D file system view – a platform, three blocks of three faces each (projected and in depth order by the
//!   plugin), lines between them, labels, a clipped text, an icon and an image under an opacity, all in a transform
//!   `view` – plus the lines `picked <hit>`, `keys <keys>` and `frame <n>` at the top left; `cv-mini` (a page of
//!   the preview pane around real folders) a rectangle and the text `mini`;
//! - the faces of block `a` have the hit id 1 and the target node `a`, those of `b` the id 2 and the node `b`,
//!   those of `c` the id 3 and the plugin's storage folder (a real folder) as target.
//!
//! Input: a button going down over a block draws `picked <id>`; a key draws `keys <keys so far>`; `right` moves the
//! transform `view` 30 pixels to the right without a new list; `space` sends the frames 1 to 5 from a thread;
//! `m` draws more rectangles than filemar paints, `r` the scene again. Every event is logged to `events.txt` as
//! `cv <what> …`.

use crate::fs::log;
use filemar_plugin_api::abi::CANVAS_PAINT_MAX;
use filemar_plugin_api::canvas::{
    DisplayList, Hit, Icon as IconElement, Image as ImageElement, Line, Point, Polygon, Rect, Rectangle, Text,
    ThemeColor,
};
use filemar_plugin_api::{
    Address, Answer, CanvasSurface, Children, ChildrenRequest, Color, DescribeRequest, Description, Error, Event,
    Host, Icon, Image, Node, NodeType, Profile, Root, StatRequest, Surface, SurfaceContent, SurfacePlace,
    SurfaceTargets,
};
use std::sync::Mutex;
use std::time::Duration;

pub const ROOT: &str = "canvas";

#[derive(Default)]
struct State {
    picked: u64,
    keys: String,
    frame: u32,
    /// The transform `view` moved to the right by so much.
    dx: f32,
}

static STATE: Mutex<State> = Mutex::new(State { picked: 0, keys: String::new(), frame: 0, dx: 0.0 });

fn state<R>(f: impl FnOnce(&mut State) -> R) -> R {
    f(&mut STATE.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
}

pub fn register(host: &Host) -> Result<(), Error> {
    let node_type = |id, label, container| NodeType { id, label, container, ..NodeType::default() };
    host.register_node_type(&node_type("cv-root", "Map", true))?;
    host.register_node_type(&node_type("cv-block", "Block", false))?;
    let red: Vec<u8> = [0xD0, 0x30, 0x30, 0xFF].repeat(16 * 16);
    host.register_icon(&Icon { id: "cv-icon", width: 16, height: 16, rgba: &red, ..Icon::default() })?;
    host.register_profile(&Profile { id: "cv-plain", ..Profile::default() })?;
    host.register_root(&Root {
        id: ROOT,
        title: "Canvas",
        scheme: "memcanvas",
        separator: "/",
        node_type: "cv-root",
        profile: "cv-plain",
        ..Root::default()
    })?;
    let canvas = |id, title, place, hover, targets| Surface {
        id,
        title,
        icon: "",
        place,
        content: SurfaceContent::Canvas(CanvasSurface { hover }),
        targets,
    };
    let roots = SurfaceTargets { roots: true, folders: false };
    host.register_surface(&canvas("cv-map", "Map", SurfacePlace::View, true, roots))?;
    let folders = SurfaceTargets { roots: false, folders: true };
    host.register_surface(&canvas("cv-mini", "Mini map", SurfacePlace::PreviewPane, false, folders))?;
    host.register_profile(&Profile {
        id: "cv-level",
        commands: &["Refresh", "Properties"],
        surfaces: &["cv-map"],
        counts: true,
        ..Profile::default()
    })
}

pub fn children(request: &ChildrenRequest) -> Answer<Children> {
    match request.node.chain.as_slice() {
        [] => Answer::Now(Children::Nodes(["a", "b", "c"].map(|id| Node::new("cv-block", id)).to_vec())),
        _ => Answer::Now(Children::Nodes(Vec::new())),
    }
}

pub fn describe(request: &DescribeRequest) -> Answer<Description> {
    let profile = if request.node.chain.is_empty() { "cv-level" } else { "" };
    Answer::Now(Description { profile: profile.into(), ..Description::default() })
}

pub fn stat(request: &StatRequest) -> Answer<Node> {
    match request.node.chain.as_slice() {
        [] => Answer::Now(Node::new("cv-root", "")),
        [id] => Answer::Now(Node::new("cv-block", id.as_str())),
        _ => Answer::Error("No such block".into()),
    }
}

fn pt(x: f32, y: f32) -> Point {
    Point { x, y }
}

/// A block of three faces – front, top, side – at (x, base) of `width` and `height`, projected obliquely.
fn block(list: &mut DisplayList, x: f32, base: f32, (width, height): (f32, f32), color: u32, hit: &Hit) {
    let (top, (ox, oy)) = (base - height, (20.0, -10.0));
    let faces = [
        (vec![pt(x, top), pt(x + width, top), pt(x + width, base), pt(x, base)], 0.0),
        (vec![pt(x, top), pt(x + ox, top + oy), pt(x + width + ox, top + oy), pt(x + width, top)], 0.25),
        (vec![pt(x + width, top), pt(x + width + ox, top + oy), pt(x + width + ox, base + oy), pt(x + width, base)], -0.25),
    ];
    for (points, shade) in faces {
        let channel = |c: u32| ((c as f32 * (1.0 + shade)).clamp(0.0, 255.0)) as u32;
        let rgb = channel(color >> 16 & 0xFF) << 16 | channel(color >> 8 & 0xFF) << 8 | channel(color & 0xFF);
        let face = Polygon { points, fill: Color::rgb(rgb).into(), border: ThemeColor::Divider.into(), border_width: 1.0 };
        list.push_hit(face, hit.clone());
    }
}

/// The scene of `cv-map`.
fn scene(host: &Host) -> DisplayList {
    let (picked, keys, frame, dx) = state(|s| (s.picked, s.keys.clone(), s.frame, s.dx));
    let mut list = DisplayList { background: ThemeColor::Background.into(), ..DisplayList::default() };
    for (i, line) in [format!("picked {picked}"), format!("keys {keys}"), format!("frame {frame}")].into_iter().enumerate() {
        list.push(Text { at: pt(8.0, 4.0 + 16.0 * i as f32), text: line, font_size: 12.0, ..Text::default() });
    }
    let node = |id: &str| host.node_path(&Address { root: ROOT.into(), chain: vec![id.into()] }).unwrap_or_default();
    let folder = host.storage_dir().to_string_lossy().into_owned();
    list.transform("view", 20.0 + dx, 70.0, 1.0, |list| {
        let platform = vec![pt(0.0, 150.0), pt(260.0, 150.0), pt(300.0, 130.0), pt(40.0, 130.0)];
        list.push(Polygon { points: platform, fill: ThemeColor::Divider.into(), ..Polygon::default() });
        let tops = vec![pt(40.0, 80.0), pt(120.0, 100.0), pt(200.0, 60.0)];
        list.push(Line { points: tops, width: 2.0, color: ThemeColor::Accent.into() });
        let blocks = [
            (0.0, 50.0, 0x4A90D9, Hit { id: 1, target: node("a"), tooltip: "Block a".into() }),
            (80.0, 30.0, 0x50B050, Hit { id: 2, target: node("b"), tooltip: "Block b".into() }),
            (160.0, 70.0, 0xD9A04A, Hit { id: 3, target: folder, tooltip: "The plugin's folder".into() }),
        ];
        for (x, height, color, hit) in &blocks {
            block(list, *x, 140.0, (40.0, *height), *color, hit);
            let label = Text { at: pt(x + 20.0, 152.0), text: hit.tooltip.clone(), font_size: 11.0, ..Text::centered() };
            list.push(label);
        }
        list.clip(Rect::new(0.0, 175.0, 80.0, 16.0), |list| {
            list.push(Text { at: pt(0.0, 175.0), text: "a text cut off by its clip".into(), ..Text::default() });
        });
        list.opacity(0.5, |list| {
            list.push(IconElement { rect: Rect::new(240.0, 0.0, 16.0, 16.0), icon: "cv-icon".into() });
            list.push(ImageElement { rect: Rect::new(260.0, 0.0, 16.0, 16.0), image: "frame".into() });
        });
    });
    list
}

/// The scene of `cv-mini`.
fn mini() -> DisplayList {
    let mut list = DisplayList::default();
    let rect = Rectangle { rect: Rect::new(4.0, 4.0, 60.0, 30.0), radius: 4.0, fill: ThemeColor::Accent.into(), ..Rectangle::default() };
    list.push_hit(rect, Hit { id: 9, tooltip: "Mini".into(), ..Hit::default() });
    list.push(Text { at: pt(8.0, 40.0), text: "mini".into(), ..Text::default() });
    list
}

/// More rectangles than filemar paints.
fn many() -> DisplayList {
    let mut list = DisplayList::default();
    for i in 0..CANVAS_PAINT_MAX + 10 {
        let (x, y) = ((i % 200) as f32 * 2.0, (i / 200) as f32 * 2.0);
        list.push(Rectangle { rect: Rect::new(x, y, 1.0, 1.0), fill: ThemeColor::Text.into(), ..Rectangle::default() });
    }
    list
}

fn present(host: &Host, surface: &str, window: Option<&str>) {
    let list = if surface == "cv-mini" { mini() } else { scene(host) };
    let _ = host.canvas_present(surface, window, &list);
}

/// The frames 1 to 5 of an animation, sent from a thread at its own pace.
fn animate(host: Host) {
    std::thread::spawn(move || {
        for n in 1..=5 {
            state(|s| s.frame = n);
            present(&host, "cv-map", None);
            std::thread::sleep(Duration::from_millis(30));
        }
    });
}

/// A blue image of 4 × 4 pixels.
fn image(host: &Host) {
    let blue = Image { width: 4, height: 4, rgba: [0x30, 0x60, 0xD0, 0xFF].repeat(16) };
    let _ = host.canvas_image("cv-map", "frame", Some(&blue));
}

/// A folder or a node as the log names it.
fn named(host: &Host, path: &str) -> String {
    match host.node_address(path) {
        Some(a) => format!("{}:/{}", a.root, a.chain.join("/")),
        None if path == host.storage_dir().to_string_lossy() => "storage".into(),
        None => path.to_owned(),
    }
}

/// Takes an event of a canvas of this file; false for other events.
pub fn event(host: &Host, event: &Event<'_>) -> bool {
    let ours = |surface: &str| surface.starts_with("cv-");
    match event {
        Event::SurfaceShown { surface, .. } if ours(surface) => {
            log(host, &format!("cv shown {surface}"));
            if *surface == "cv-map" {
                image(host);
            }
            present(host, surface, None);
        }
        Event::SurfaceHidden { surface } if ours(surface) => log(host, &format!("cv hidden {surface}")),
        Event::SurfaceSelection { surface, paths, focused, .. } if ours(surface) => {
            let focused = focused.map(|f| named(host, f)).unwrap_or_default();
            log(host, &format!("cv selection {} {focused}", paths.len()));
        }
        Event::CanvasSize { surface, window, .. } => {
            log(host, &format!("cv size {surface}"));
            present(host, surface, Some(window));
        }
        Event::CanvasPointerDown { surface, button, clicks, hit, .. } => {
            log(host, &format!("cv down {button:?} {clicks} {hit}"));
            if *hit != 0 {
                state(|s| s.picked = *hit);
                present(host, surface, None);
            }
        }
        Event::CanvasPointerUp { hit, .. } => log(host, &format!("cv up {hit}")),
        Event::CanvasPointerMove { hit, buttons, .. } => log(host, &format!("cv move {hit} {}", buttons.none())),
        Event::CanvasWheel { dy, .. } => log(host, &format!("cv wheel {dy}")),
        Event::CanvasKeyDown { surface, window, key, text, .. } => {
            log(host, &format!("cv key {key} {text}"));
            match *key {
                "right" => {
                    let dx = state(|s| {
                        s.dx += 30.0;
                        s.dx
                    });
                    let _ = host.canvas_transform(surface, Some(window), "view", (20.0 + dx, 70.0), 1.0);
                }
                "space" => animate(*host),
                "m" => drop(host.canvas_present(surface, None, &many())),
                _ => {
                    state(|s| s.keys.push_str(key));
                    present(host, surface, None);
                }
            }
        }
        Event::CanvasKeyUp { key, .. } => log(host, &format!("cv key-up {key}")),
        Event::CanvasFocus { focused, .. } => log(host, &format!("cv focus {focused}")),
        Event::CanvasVisibility { surface, visible, .. } => log(host, &format!("cv visible {surface} {visible}")),
        Event::CanvasMotion { reduced, .. } => log(host, &format!("cv motion {reduced}")),
        _ => return false,
    }
    true
}

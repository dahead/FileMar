//! 26.7: how nodes look. The root `look` (scheme `memlook`) holds notes – nodes of the type `note`, shown with the
//! icon `look-icon` (16 and 32 pixels, and one for dark themes) under filemar's link arrow, with a field "Words" –:
//!
//! - a list shows `a.lookdoc` (2 words), `b.txt` (4 words), `locked` (a `sealed` node: nothing to read) and the
//!   box `pinned` with `p1.txt` and `p2.txt`;
//! - the navigation pane (the section "VFS look") shows only the box `pinned`, which expands into `p1.txt`: the
//!   request says where the children are shown;
//! - what a note holds is read and written through the stream; `b.txt` keeps what is written to it;
//! - providers for `.lookdoc`: a preview answered later from another thread, which reads the node with the
//!   host's `read` – a document with a picture, its caption and the node's text – and a Properties section "Look
//!   facts" with the number of bytes read the same way.

use filemar_plugin_api::abi::ICON_LINK;
use filemar_plugin_api::{
    Address, Answer, Bytes, Children, ChildrenRequest, DocLine, Document, Error, Field, FieldKind, FileTypes, Host,
    Icon, Image, LineStyle, Node, NodeType, Place, Preview, PreviewRequest, Profile, PropertiesRequest, ReadRequest,
    Root, StatRequest, WriteRequest,
};
use std::sync::Mutex;

pub const ROOT: &str = "look";
const EXTENSIONS: &[&str] = &["lookdoc"];

/// What was written to `b.txt`.
static WRITTEN: Mutex<Option<Vec<u8>>> = Mutex::new(None);

pub fn register(host: &Host) -> Result<(), Error> {
    let pixels = |side: u32, rgba: [u8; 4]| rgba.repeat((side * side) as usize);
    let image = |side, rgba: &[u8], dark| {
        host.register_icon(&Icon { id: "look-icon", width: side, height: side, rgba, dark, ..Icon::default() })
    };
    image(16, &pixels(16, [200, 40, 40, 255]), false)?;
    image(32, &pixels(32, [200, 40, 40, 255]), false)?;
    image(16, &pixels(16, [240, 200, 200, 255]), true)?;
    host.register_node_type(&NodeType { id: "look-box", label: "Box", container: true, ..NodeType::default() })?;
    let note = NodeType {
        id: "note",
        label: "Note",
        icon: "look-icon",
        overlay: ICON_LINK,
        can_read: true,
        ..NodeType::default()
    };
    host.register_node_type(&NodeType { can_write: true, can_seek: true, ..note })?;
    host.register_node_type(&NodeType { id: "sealed", label: "Sealed note", can_read: false, ..note })?;
    host.register_field(&Field { id: "look-words", title: "Words", kind: FieldKind::Number, ..Field::default() })?;
    host.register_profile(&Profile {
        id: "notes",
        fields: &["look-words"],
        type_column: true,
        commands: filemar_plugin_api::files::COMMANDS,
        counts: true,
        ..Profile::default()
    })?;
    host.register_root(&Root {
        id: ROOT,
        title: "Look",
        scheme: "memlook",
        separator: "/",
        node_type: "look-box",
        profile: "notes",
        ..Root::default()
    })?;
    let types = |id| FileTypes { id, extensions: EXTENSIONS };
    host.register_preview_provider(&types("look-preview"), false)?;
    host.register_properties_provider(&types("look-facts"), "Look facts", false)?;
    host.register_node_section("look-tree", "VFS look", &Address::root(ROOT))
}

/// What the note `id` holds.
fn text(id: &str) -> Option<Vec<u8>> {
    match id {
        "a.lookdoc" => Some(b"alpha beta".to_vec()),
        "b.txt" => Some(WRITTEN.lock().ok()?.clone().unwrap_or_else(|| b"plain text of b".to_vec())),
        "p1.txt" | "p2.txt" => Some(format!("pinned {id}").into_bytes()),
        _ => None,
    }
}

fn note(id: &str) -> Node {
    let words = text(id).map_or(0, |t| String::from_utf8_lossy(&t).split_whitespace().count());
    Node::new("note", id).with([(words as i64).into()])
}

pub fn children(request: &ChildrenRequest) -> Answer<Children> {
    let pinned = Node { has_children: true, ..Node::new("look-box", "pinned") };
    let navigation = request.place == Place::Navigation;
    let chain: Vec<&str> = request.node.chain.iter().map(String::as_str).collect();
    Answer::Now(Children::Nodes(match (chain.as_slice(), navigation) {
        ([], true) => vec![pinned],
        ([], false) => vec![note("a.lookdoc"), note("b.txt"), Node::new("sealed", "locked"), pinned],
        (["pinned"], true) => vec![note("p1.txt")],
        (["pinned"], false) => vec![note("p1.txt"), note("p2.txt")],
        _ => return Answer::Error("No such box".into()),
    }))
}

pub fn stat(request: &StatRequest) -> Answer<Node> {
    match request.node.chain.last().map(String::as_str) {
        Some("pinned") => Answer::Now(Node::new("look-box", "pinned")),
        Some("locked") => Answer::Now(Node::new("sealed", "locked")),
        Some(id) if text(id).is_some() => Answer::Now(note(id)),
        _ => Answer::Error("No such note".into()),
    }
}

pub fn read(request: &ReadRequest) -> Answer<Bytes> {
    let Some(held) = request.node.chain.last().and_then(|id| text(id)) else {
        return Answer::Error("No such note".into());
    };
    let start = (request.offset as usize).min(held.len());
    let stop = start.saturating_add(request.length as usize).min(held.len());
    Answer::Now(Bytes { bytes: held[start..stop].to_vec(), end: stop == held.len() })
}

pub fn write(request: &WriteRequest<'_>) -> Answer<()> {
    if request.node.chain.last().map(String::as_str) != Some("b.txt") {
        return Answer::Error("This note cannot be written".into());
    }
    let Ok(mut written) = WRITTEN.lock() else { return Answer::Error("Busy".into()) };
    if request.flags.discard {
        return Answer::Now(());
    }
    let held = written.get_or_insert_with(Vec::new);
    if request.flags.truncate {
        held.clear();
    }
    held.truncate(request.offset as usize);
    held.extend_from_slice(request.bytes);
    Answer::Now(())
}

/// Whether the request is about one of this root's notes for the providers of this file.
pub fn provides(provider: &str) -> bool {
    provider.starts_with("look-")
}

/// The preview of a `.lookdoc` node: read with the host's `read` on another thread, answered later.
pub fn preview(host: &Host, request: &PreviewRequest<'_>) -> Answer<Preview> {
    let (host, job, path) = (*host, request.job, request.path.to_owned());
    std::thread::spawn(move || {
        let held = match host.read_for(job, &path, 0, 1 << 20) {
            Ok(held) => String::from_utf8_lossy(&held.bytes).into_owned(),
            Err(e) => {
                let _ = host.answer_error(job, &e.to_string());
                return;
            }
        };
        let picture = Image { width: 4, height: 2, rgba: [40, 200, 40, 255].repeat(8) };
        let mut lines = vec![DocLine::picture(picture, "A picture")];
        lines.extend(held.lines().map(|line| DocLine::new(LineStyle::Body, line)));
        let _ = host.answer_document(job, &Document { lines, wrap: true }, "look");
    });
    Answer::Later
}

/// The Properties section of a `.lookdoc` node: the bytes it holds, read the same way.
pub fn properties(host: &Host, request: &PropertiesRequest<'_>) -> Answer<Vec<(String, String)>> {
    let (host, job, path) = (*host, request.job, request.path.to_owned());
    std::thread::spawn(move || {
        let _ = match host.read_for(job, &path, 0, 1 << 20) {
            Ok(held) => host.answer_rows(job, &[("Bytes".to_owned(), held.bytes.len().to_string())]),
            Err(e) => host.answer_error(job, &e.to_string()),
        };
    });
    Answer::Later
}

//! The plugins' nodes for filemar's file operations ([`PluginNodes`], core's `file_ops::nodes::Nodes`): copy and
//! move between real folders and nodes, and between the roots of plugins. A node is stated with `stat`, a
//! container's children read like a list reads them, a container made with `create`, what a node holds read and
//! written through the streams ([`super::stream`]) and sources removed with `delete`. What the engine learns of a
//! node's size and times comes from its values in the fields of the kinds `FIELD_LENGTH`, `FIELD_CHANGED` and
//! `FIELD_CREATED`; a node written gets the times of what it copies in the same fields with its last write.
//!
//! A container takes written nodes of the first node type its type creates that holds bytes and can be written,
//! and containers of the first container type it creates.

use super::stream::{Reader, Stat, StreamError, Target, Writer};
use filemar_core::chain;
use filemar_core::control::Control;
use filemar_core::file_ops::nodes::{NodeError, NodeMeta, NodeRead, NodeWrite, Nodes, Takes, Times};
use filemar_core::virtual_folder;
use filemar_plugin_api::abi::{
    CAN_READ, CAN_SEEK, CAN_WRITE, FIELD_CHANGED, FIELD_CREATED, FIELD_LENGTH, NODE_TYPE_CONTAINER, PLACE_LIST,
};
use filemar_plugin_host::client::{Address, Answer, AskWhat, JobMsg, NodeList, OwnedValue, Value};
use std::path::{Path, PathBuf};
use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;

/// How often a wait for children looks whether the operation was cancelled.
const POLL: Duration = Duration::from_millis(50);

/// The plugins' nodes behind filemar's file operations.
pub struct PluginNodes;

fn failed(e: StreamError) -> NodeError {
    match e {
        StreamError::Stopped => NodeError::Stopped,
        other => NodeError::Failed(other.text()),
    }
}

fn not_running(plugin: &str) -> NodeError {
    NodeError::Failed(filemar_core::tf!("The plugin “{}” is not running.", plugin))
}

/// A stop for the streams: the operation was cancelled.
fn stop_of(control: &Control) -> impl Fn() -> bool + Send + 'static {
    let control = control.clone();
    move || control.is_cancelled()
}

/// The kinds of the fields the values of the children of `container` follow (its profile's).
fn field_kinds(plugin: &str, container: &Path) -> Vec<u32> {
    let profile = super::profiles::of_level(container);
    let fields = profile.map(|p| p.fields.clone()).unwrap_or_default();
    fields.iter().map(|id| super::types::field_kind(plugin, id).unwrap_or(0)).collect()
}

/// Node `i` of `nodes`, a child of `container` (whose children's values follow `kinds`), as the engine sees it.
fn meta_of(plugin: &str, container: &str, nodes: &NodeList, i: usize, kinds: &[u32]) -> NodeMeta {
    let mut path = container.to_owned();
    for segment in nodes.chain(i) {
        chain::push(&mut path, segment);
    }
    chain::push(&mut path, nodes.id(i));
    let caps = super::types::capabilities(plugin, nodes.node_type(i));
    let number = |kind: u32| {
        let field = kinds.iter().position(|&k| k == kind)?;
        match nodes.value(i, field) {
            Value::Number(n) => Some(n),
            _ => None,
        }
    };
    let container = nodes.is_container(i);
    if container {
        super::kinds::note(&path, nodes.node_type(i));
    }
    NodeMeta {
        path: path.into(),
        label: nodes.label(i).to_owned(),
        id: nodes.id(i).to_owned(),
        container,
        readable: caps & CAN_READ != 0,
        can_seek: caps & CAN_SEEK != 0,
        length: number(FIELD_LENGTH).and_then(|n| u64::try_from(n).ok()),
        times: Times { changed: number(FIELD_CHANGED), created: number(FIELD_CREATED) },
    }
}

/// The node types a copy makes in the container `path`: (written nodes, containers).
fn made_types(path: &Path, control: &Control) -> (Option<(String, u32)>, Option<String>) {
    let container_type = super::kinds::of(path, &|| control.is_cancelled());
    made_by(path, &container_type)
}

/// Whether copies can go into the container `path` – nodes that hold bytes can be written into it – by what is
/// known of its type without asking its plugin (drop targets, Paste): false for a container whose type is unknown.
/// Whether folders can go in too shows when one is copied.
pub fn takes_copies(path: &Path) -> bool {
    let Some(container_type) = super::kinds::known(path) else { return false };
    made_by(path, &container_type).0.is_some()
}

/// Whether copies of files or of another root's nodes can go into `target`: a real folder, or a container that
/// takes them ([`takes_copies`]).
pub fn target_takes(target: &Path) -> bool {
    if virtual_folder::vfs_level(target).is_some() {
        return takes_copies(target);
    }
    let none = target.as_os_str().is_empty() || virtual_folder::is_virtual(target);
    !none && !crate::archive::in_archive(target)
}

/// Whether `nodes` can be copied out of their root into `target` ([`target_takes`]); a container of their own
/// root is their plugin's matter (`super::ops::can_transfer`).
pub fn go_out_into(nodes: &[PathBuf], target: &Path) -> bool {
    fn root(path: &Path) -> Option<(&str, &str)> {
        virtual_folder::vfs_level(path).map(|l| (l.plugin, l.folder))
    }
    let to = root(target);
    !nodes.is_empty() && nodes.iter().all(|n| root(n).is_some() && root(n) != to) && target_takes(target)
}

/// [`made_types`] for a container of the type `container_type`.
fn made_by(path: &Path, container_type: &str) -> (Option<(String, u32)>, Option<String>) {
    let Some(plugin) = virtual_folder::vfs_level(path).map(|l| l.plugin) else { return (None, None) };
    let created = super::types::creatable(plugin, container_type);
    let of = |id: &String| super::types::get(plugin, id);
    let written = created.iter().find_map(|(id, _)| {
        let t = of(id)?;
        (t.flags & NODE_TYPE_CONTAINER == 0 && t.capabilities & CAN_WRITE != 0).then(|| (id.clone(), t.capabilities))
    });
    let containers = created.iter().find(|(id, _)| of(id).is_some_and(|t| t.flags & NODE_TYPE_CONTAINER != 0));
    (written, containers.map(|(id, _)| id.clone()))
}

/// Runs a request with one answer about the node `path` (`what`), or about its root (`at_root`).
fn ask(path: &Path, what: AskWhat, at_root: bool, control: &Control) -> Result<Answer, NodeError> {
    let (plugin, mut ask) = super::jobs::about(path, what).ok_or_else(|| not_running(""))?;
    if at_root {
        ask.node = Address::root(&ask.node.root);
    }
    let client = super::super::providers::client().ok_or_else(|| not_running(plugin))?;
    match super::jobs::ask(&client, plugin, ask, &|| control.is_cancelled()) {
        Ok(Some(Answer::Error(text))) => Err(NodeError::Failed(text)),
        Ok(Some(answer)) => Ok(answer),
        Ok(None) => Err(NodeError::Failed(filemar_core::tf!("The plugin “{}” cannot do this.", plugin))),
        Err(()) if control.is_cancelled() => Err(NodeError::Stopped),
        Err(()) => Err(not_running(plugin)),
    }
}

/// The node `path` as the file operations see it, with its plugin's statement and the `CAN_*` of its type.
pub fn stated(path: &Path, stop: &dyn Fn() -> bool) -> Result<(NodeMeta, Stat, u32), StreamError> {
    let (stat, caps) = super::stream::node(path, stop)?;
    let level = virtual_folder::vfs_level(path).ok_or_else(|| StreamError::NotRunning(String::new()))?;
    let container = super::facts::container(path).unwrap_or_default();
    let kinds = field_kinds(level.plugin, &container);
    let mut meta = meta_of(level.plugin, &container.to_string_lossy(), &stat.nodes, 0, &kinds);
    // A node's path is the one it was asked by (a stat answers no chain).
    meta.path = path.to_path_buf();
    meta.id = chain::last(level.argument).map(|id| id.into_owned()).unwrap_or_default();
    Ok((meta, stat, caps))
}

/// Writes the local file `file` as what the node `path` of the type `node_type` holds from now on, dated by the
/// file's time of last change where a field of the node's container takes it; `report` hears the bytes written.
pub fn write_from(
    path: &Path,
    node_type: &str,
    file: &Path,
    stop: impl Fn() -> bool + Send + 'static,
    report: &dyn Fn(u64),
) -> Result<(), StreamError> {
    use std::io::Read as _;
    let failed = |e: std::io::Error| StreamError::Failed(e.to_string());
    let mut source = std::fs::File::open(file).map_err(failed)?;
    let changed = source.metadata().and_then(|m| m.modified()).ok().map(filemar_core::dir_reader::unix_secs);
    let mut writer = Writer::create(path, node_type, stop)?;
    let mut chunk = vec![0; super::stream::CHUNK];
    let mut written = 0;
    loop {
        let n = source.read(&mut chunk).map_err(failed)?;
        if n == 0 {
            break;
        }
        writer.write_chunk(&chunk[..n])?;
        written += n as u64;
        report(written);
    }
    let plugin = virtual_folder::vfs_level(path).map(|l| l.plugin).unwrap_or_default();
    let container = super::facts::container(path).unwrap_or_default();
    writer.finish_with(values_of(&field_kinds(plugin, &container), Times { changed, created: None }))
}

impl Nodes for PluginNodes {
    fn stat(&self, path: &Path, control: &Control) -> Result<NodeMeta, NodeError> {
        stated(path, &|| control.is_cancelled()).map(|(meta, ..)| meta).map_err(failed)
    }

    fn children(&self, path: &Path, control: &Control) -> Result<Vec<NodeMeta>, NodeError> {
        let what = AskWhat::Children { refresh: true, place: PLACE_LIST };
        let (plugin, ask) = super::jobs::about(path, what).ok_or_else(|| not_running(""))?;
        let client = super::super::providers::client().ok_or_else(|| not_running(plugin))?;
        let key = path.to_string_lossy();
        let read = super::jobs::read(&client, plugin, &key, ask);
        let kinds = field_kinds(plugin, path);
        let mut children = Vec::new();
        loop {
            if control.is_cancelled() {
                return Err(NodeError::Stopped);
            }
            let msg = match read.next(POLL) {
                Ok(msg) => msg,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return Err(not_running(plugin)),
            };
            let JobMsg::Answer { answer, done } = &*msg else { continue };
            match answer {
                Some(Answer::Nodes(nodes)) => {
                    children.extend((0..nodes.len()).map(|i| meta_of(plugin, &key, nodes, i, &kinds)));
                }
                Some(Answer::Error(text)) => return Err(NodeError::Failed(text.clone())),
                Some(Answer::Message { text, .. }) => return Err(NodeError::Failed(text.clone())),
                _ => {}
            }
            if *done {
                return Ok(children);
            }
        }
    }

    fn takes(&self, path: &Path, control: &Control) -> Result<Takes, NodeError> {
        let (written, containers) = made_types(path, control);
        if control.is_cancelled() {
            return Err(NodeError::Stopped);
        }
        let seek = written.as_ref().is_some_and(|(_, caps)| caps & CAN_SEEK != 0);
        Ok(Takes { written: written.is_some(), seek, containers: containers.is_some() })
    }

    fn create_container(&self, path: &Path, name: &str, control: &Control) -> Result<PathBuf, NodeError> {
        let (_, made) = made_types(path, control);
        let node_type = made.ok_or_else(|| NodeError::Failed(StreamError::Unsupported { reading: false }.text()))?;
        let what = AskWhat::Create { node_type: node_type.clone(), name: name.to_owned() };
        let Answer::Address(node) = ask(path, what, false, control)? else {
            return Err(NodeError::Failed(String::new()));
        };
        let plugin = virtual_folder::vfs_level(path).map(|l| l.plugin).unwrap_or_default();
        let made = chain::path(plugin, &node.root, &node.chain);
        super::kinds::note(&made, &node_type);
        Ok(made.into())
    }

    fn read(&self, node: &NodeMeta, offset: u64, control: &Control) -> Result<Box<dyn NodeRead>, NodeError> {
        let reader = Reader::open(&node.path, offset, stop_of(control)).map_err(failed)?;
        Ok(Box::new(NodeReader(reader)))
    }

    fn write(
        &self,
        path: &Path,
        name: &str,
        resume_at: Option<u64>,
        control: &Control,
    ) -> Result<Box<dyn NodeWrite>, NodeError> {
        let (written, _) = made_types(path, control);
        let (node_type, _) = written.ok_or_else(|| failed(StreamError::Unsupported { reading: false }))?;
        let node = PathBuf::from(chain::child(&path.to_string_lossy(), name));
        let target = Target::of_type(&node, &node_type).map_err(failed)?;
        let writer = Writer::over(target, resume_at, Box::new(stop_of(control))).map_err(failed)?;
        let plugin = virtual_folder::vfs_level(path).map(|l| l.plugin).unwrap_or_default();
        Ok(Box::new(NodeWriter { writer, kinds: field_kinds(plugin, path) }))
    }

    fn delete(&self, nodes: &[PathBuf], control: &Control) -> Result<(), NodeError> {
        let Some(first) = nodes.first() else { return Ok(()) };
        let address = |path: &PathBuf| super::jobs::about(path, AskWhat::Stat).map(|(_, ask)| ask.node);
        let nodes = nodes.iter().map(address).collect::<Option<Vec<_>>>().ok_or_else(|| not_running(""))?;
        match ask(first, AskWhat::Delete { nodes, trash: false }, true, control)? {
            Answer::Done => Ok(()),
            _ => Err(NodeError::Failed(String::new())),
        }
    }
}

struct NodeReader(Reader);

impl NodeRead for NodeReader {
    fn next_chunk(&mut self) -> Result<Option<Vec<u8>>, NodeError> {
        self.0.next_chunk().map_err(failed)
    }
}

/// A node being written; `kinds`: the kinds of the fields of its container's profile.
struct NodeWriter {
    writer: Writer,
    kinds: Vec<u32>,
}

impl NodeWrite for NodeWriter {
    fn write_chunk(&mut self, bytes: &[u8]) -> Result<(), NodeError> {
        self.writer.write_chunk(bytes).map_err(failed)
    }

    fn finish(self: Box<Self>, times: Times) -> Result<(), NodeError> {
        let NodeWriter { writer, kinds } = *self;
        writer.finish_with(values_of(&kinds, times)).map_err(failed)
    }
}

/// The values a written node takes: `times` in the fields of their kinds, nothing in the others; none at all
/// when no field takes a time.
fn values_of(kinds: &[u32], times: Times) -> Vec<OwnedValue> {
    let value = |kind: &u32| match *kind {
        FIELD_CHANGED => times.changed.map_or(OwnedValue::None, OwnedValue::Number),
        FIELD_CREATED => times.created.map_or(OwnedValue::None, OwnedValue::Number),
        _ => OwnedValue::None,
    };
    let values: Vec<OwnedValue> = kinds.iter().map(value).collect();
    if values.iter().all(|v| *v == OwnedValue::None) { Vec::new() } else { values }
}

#[cfg(test)]
mod tests {
    use super::*;
    use filemar_plugin_api::abi::{FIELD_SIZE, FIELD_TEXT};

    #[test]
    fn a_written_node_takes_the_times_in_the_fields_of_their_kinds() {
        let times = Times { changed: Some(100), created: None };
        let kinds = [FIELD_TEXT, FIELD_LENGTH, FIELD_CHANGED, FIELD_CREATED];
        let none = OwnedValue::None;
        assert_eq!(values_of(&kinds, times), [none.clone(), none.clone(), OwnedValue::Number(100), none]);
        assert!(values_of(&[FIELD_SIZE, FIELD_CREATED], times).is_empty(), "no field takes a known time");
    }
}

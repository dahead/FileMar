//! Copy and move between real folders and nodes, against nodes kept in memory.

use super::nodes::{NodeError, NodeMeta, NodeRead, NodeWrite, Nodes, Takes, Times};
use super::*;
use crate::chain;
use std::collections::BTreeMap;
use std::fs;
use std::sync::Mutex;

#[derive(Clone, Default)]
struct MemNode {
    label: String,
    container: bool,
    bytes: Vec<u8>,
    times: Times,
}

/// Nodes by path; what was asked is logged.
#[derive(Default)]
struct Mem {
    nodes: Mutex<BTreeMap<String, MemNode>>,
    log: Mutex<Vec<String>>,
    /// Reads and writes may start at an offset.
    seek: bool,
    /// Cancelled after the first chunk read or written.
    cancel: Option<Control>,
}

fn node_path(root: &str, ids: &[&str]) -> String {
    chain::path("mem", root, ids)
}

impl Mem {
    fn new(seek: bool) -> Arc<Mem> {
        let mem = Mem { seek, ..Mem::default() };
        for root in ["r", "r2"] {
            mem.put(root, &[], MemNode { container: true, ..MemNode::default() });
        }
        Arc::new(mem)
    }

    fn put(&self, root: &str, ids: &[&str], node: MemNode) {
        self.nodes.lock().unwrap().insert(node_path(root, ids), node);
    }

    fn file(&self, root: &str, ids: &[&str], bytes: &[u8], changed: i64) {
        let times = Times { changed: Some(changed), created: Some(changed - 10) };
        self.put(root, ids, MemNode { bytes: bytes.to_vec(), times, ..MemNode::default() });
    }

    fn get(&self, root: &str, ids: &[&str]) -> Option<MemNode> {
        self.nodes.lock().unwrap().get(&node_path(root, ids)).cloned()
    }

    fn log(&self, line: String) {
        self.log.lock().unwrap().push(line);
    }

    fn logged(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }

    fn meta(&self, path: &str, node: &MemNode) -> NodeMeta {
        let level = crate::virtual_folder::vfs_level(Path::new(path)).unwrap();
        let id = chain::last(level.argument).map(|id| id.into_owned()).unwrap_or_default();
        NodeMeta {
            path: path.into(),
            label: if node.label.is_empty() { id.clone() } else { node.label.clone() },
            id,
            container: node.container,
            readable: !node.container,
            can_seek: self.seek,
            length: (!node.container).then_some(node.bytes.len() as u64),
            times: node.times,
        }
    }
}

struct MemRead(Vec<u8>, Option<Control>);

impl NodeRead for MemRead {
    fn next_chunk(&mut self) -> Result<Option<Vec<u8>>, NodeError> {
        if self.0.is_empty() {
            return Ok(None);
        }
        let rest = self.0.split_off(self.0.len().min(4));
        if let Some(control) = self.1.take() {
            control.cancel();
        }
        Ok(Some(std::mem::replace(&mut self.0, rest)))
    }
}

struct MemWrite {
    mem: Arc<Mem>,
    path: String,
    bytes: Vec<u8>,
    done: bool,
}

impl NodeWrite for MemWrite {
    fn write_chunk(&mut self, bytes: &[u8]) -> Result<(), NodeError> {
        self.bytes.extend_from_slice(bytes);
        if let Some(control) = &self.mem.cancel {
            control.cancel();
        }
        Ok(())
    }

    fn finish(mut self: Box<Self>, times: Times) -> Result<(), NodeError> {
        self.done = true;
        let node = MemNode { bytes: std::mem::take(&mut self.bytes), times, ..MemNode::default() };
        self.mem.log(format!("finished {} {} {:?}", self.path, node.bytes.len(), times.changed));
        self.mem.nodes.lock().unwrap().insert(self.path.clone(), node);
        Ok(())
    }
}

impl Drop for MemWrite {
    fn drop(&mut self) {
        if !self.done {
            self.mem.log(format!("discarded {}", self.path));
        }
    }
}

/// The nodes as copy and move see them.
struct MemNodes(Arc<Mem>);

impl Nodes for MemNodes {
    fn stat(&self, path: &Path, _: &Control) -> Result<NodeMeta, NodeError> {
        let key = path.to_str().unwrap();
        let node = self.0.nodes.lock().unwrap().get(key).cloned();
        node.map(|n| self.0.meta(key, &n)).ok_or_else(|| NodeError::Failed("missing".into()))
    }

    fn children(&self, path: &Path, _: &Control) -> Result<Vec<NodeMeta>, NodeError> {
        let prefix = format!("{}/", path.to_str().unwrap());
        let nodes = self.0.nodes.lock().unwrap();
        let inside = |key: &String| key.strip_prefix(&prefix).is_some_and(|rest| !rest.contains('/'));
        Ok(nodes.iter().filter(|(k, _)| inside(k)).map(|(k, n)| self.0.meta(k, n)).collect())
    }

    fn takes(&self, _: &Path, _: &Control) -> Result<Takes, NodeError> {
        Ok(Takes { written: true, seek: self.0.seek, containers: true })
    }

    fn create_container(&self, path: &Path, name: &str, _: &Control) -> Result<PathBuf, NodeError> {
        let key = chain::child(path.to_str().unwrap(), name);
        self.0.log(format!("made {key}"));
        self.0.nodes.lock().unwrap().insert(key.clone(), MemNode { container: true, ..MemNode::default() });
        Ok(key.into())
    }

    fn read(&self, node: &NodeMeta, offset: u64, _: &Control) -> Result<Box<dyn NodeRead>, NodeError> {
        let held = self.0.nodes.lock().unwrap().get(node.path.to_str().unwrap()).cloned().unwrap_or_default();
        self.0.log(format!("read {} {offset}", node.path.display()));
        Ok(Box::new(MemRead(held.bytes[offset as usize..].to_vec(), self.0.cancel.clone())))
    }

    fn write(&self, path: &Path, name: &str, at: Option<u64>, _: &Control) -> Result<Box<dyn NodeWrite>, NodeError> {
        let key = chain::child(path.to_str().unwrap(), name);
        let held = self.0.nodes.lock().unwrap().get(&key).map(|n| n.bytes.clone()).unwrap_or_default();
        let bytes = at.map(|at| held[..at as usize].to_vec()).unwrap_or_default();
        self.0.log(format!("write {key} {at:?}"));
        Ok(Box::new(MemWrite { mem: self.0.clone(), path: key, bytes, done: false }))
    }

    fn delete(&self, nodes: &[PathBuf], _: &Control) -> Result<(), NodeError> {
        let keys: Vec<String> = nodes.iter().map(|p| p.to_str().unwrap().to_owned()).collect();
        self.0.log(format!("deleted {}", keys.join(",")));
        self.0
            .nodes
            .lock()
            .unwrap()
            .retain(|k, _| !keys.iter().any(|gone| k == gone || k.starts_with(&format!("{gone}/"))));
        Ok(())
    }
}

fn ctx(mem: &Arc<Mem>, resolution: Resolution) -> OpContext {
    OpContext {
        case: PathCase::Sensitive,
        trash: Arc::new(NoTrash),
        files: Arc::new(PortableFiles),
        conflicts: Arc::new(FixedDecision(resolution)),
        nodes: Arc::new(MemNodes(mem.clone())),
        names: NameRules::POSIX,
    }
}

fn transfer(kind: OpKind, sources: Vec<PathBuf>, target: impl Into<PathBuf>, ctx: &OpContext) -> OpOutcome {
    transfer_with(kind, sources, target, ctx, &Control::new())
}

fn transfer_with(
    kind: OpKind,
    sources: Vec<PathBuf>,
    target: impl Into<PathBuf>,
    ctx: &OpContext,
    control: &Control,
) -> OpOutcome {
    let request = OpRequest { kind, sources, target: Some(target.into()) };
    run(&request, ctx, control, &Progress::default())
}

#[test]
fn a_folder_moved_into_a_container_arrives_with_its_times_and_leaves() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    fs::create_dir_all(src.join("dir/sub")).unwrap();
    fs::write(src.join("a.txt"), "A").unwrap();
    fs::write(src.join("dir/sub/c.txt"), "CCCCCCCCC").unwrap();
    filetime::set_file_mtime(src.join("a.txt"), filetime::FileTime::from_unix_time(1_600_000_000, 0)).unwrap();
    let mem = Mem::new(false);
    let sources = vec![src.join("a.txt"), src.join("dir")];
    let out = transfer(OpKind::Move, sources, node_path("r", &[]), &ctx(&mem, Resolution::Skip));
    assert!(out.errors.is_empty(), "{}", out.errors_text());
    let a = mem.get("r", &["a.txt"]).unwrap();
    assert_eq!((a.bytes.as_slice(), a.times.changed), (b"A".as_slice(), Some(1_600_000_000)));
    assert!(mem.get("r", &["dir"]).unwrap().container);
    assert_eq!(mem.get("r", &["dir", "sub", "c.txt"]).unwrap().bytes, b"CCCCCCCCC");
    assert!(!src.join("a.txt").exists() && !src.join("dir").exists(), "a move leaves nothing behind");
    assert!(out.created.is_empty() && out.moved.is_empty(), "nothing a node holds can be undone by filemar");
}

#[test]
fn nodes_come_out_named_by_their_valid_labels_with_their_times() {
    let dir = tempfile::tempdir().unwrap();
    let mem = Mem::new(false);
    mem.put("r", &["x"], MemNode { container: true, ..MemNode::default() });
    mem.file("r", &["x", "f"], b"data", 1_500_000_000);
    let label = MemNode { label: "a/b.txt".into(), ..mem.get("r", &["x", "f"]).unwrap() };
    mem.put("r", &["x", "f"], label);
    let out = transfer(OpKind::Copy, vec![node_path("r", &["x"]).into()], dir.path(), &ctx(&mem, Resolution::Skip));
    assert!(out.errors.is_empty(), "{}", out.errors_text());
    assert_eq!(out.created, [dir.path().join("x")]);
    let copy = dir.path().join("x/a_b.txt");
    assert_eq!(fs::read(&copy).unwrap(), b"data");
    let modified = filetime::FileTime::from_last_modification_time(&fs::metadata(&copy).unwrap());
    assert_eq!(modified.unix_seconds(), 1_500_000_000);
    assert!(mem.get("r", &["x", "f"]).is_some(), "a copy keeps its source");
}

#[test]
fn a_shorter_target_continues_where_both_sides_can_seek_else_it_is_written_anew() {
    let dir = tempfile::tempdir().unwrap();
    let big = dir.path().join("big.bin");
    fs::write(&big, "0123456789").unwrap();
    for seek in [true, false] {
        let mem = Mem::new(seek);
        mem.file("r", &["big.bin"], b"01234", 1);
        let out = transfer(OpKind::Copy, vec![big.clone()], node_path("r", &[]), &ctx(&mem, Resolution::Resume));
        assert!(out.errors.is_empty(), "{}", out.errors_text());
        assert_eq!(mem.get("r", &["big.bin"]).unwrap().bytes, b"0123456789");
        let at = if seek { "Some(5)" } else { "None" };
        assert!(mem.logged().contains(&format!("write {} {at}", node_path("r", &["big.bin"]))), "{:?}", mem.logged());
    }
    // And out of a node into a real file.
    let mem = Mem::new(true);
    mem.file("r", &["n.bin"], b"abcdef", 1);
    fs::write(dir.path().join("n.bin"), "abc").unwrap();
    let out =
        transfer(OpKind::Copy, vec![node_path("r", &["n.bin"]).into()], dir.path(), &ctx(&mem, Resolution::Resume));
    assert!(out.errors.is_empty(), "{}", out.errors_text());
    assert_eq!(fs::read(dir.path().join("n.bin")).unwrap(), b"abcdef");
    assert!(mem.logged().contains(&format!("read {} 3", node_path("r", &["n.bin"]))), "{:?}", mem.logged());
}

#[test]
fn a_container_moved_to_another_root_leaves_in_one_request() {
    let mem = Mem::new(false);
    mem.put("r", &["a"], MemNode { container: true, ..MemNode::default() });
    mem.file("r", &["a", "x"], b"1", 1);
    mem.file("r", &["a", "y"], b"2", 2);
    let out =
        transfer(OpKind::Move, vec![node_path("r", &["a"]).into()], node_path("r2", &[]), &ctx(&mem, Resolution::Skip));
    assert!(out.errors.is_empty(), "{}", out.errors_text());
    assert_eq!(mem.get("r2", &["a", "y"]).unwrap().bytes, b"2");
    assert_eq!(mem.get("r2", &["a", "x"]).unwrap().times.changed, Some(1));
    let deleted: Vec<String> = mem.logged().into_iter().filter(|l| l.starts_with("deleted")).collect();
    assert_eq!(deleted, [format!("deleted {}", node_path("r", &["a"]))]);
    assert!(mem.get("r", &["a", "x"]).is_none());
}

#[test]
fn a_skipped_child_keeps_its_container_and_the_others_leave() {
    let mem = Mem::new(false);
    mem.put("r", &["a"], MemNode { container: true, ..MemNode::default() });
    mem.file("r", &["a", "x"], b"1", 1);
    mem.file("r", &["a", "y"], b"2", 2);
    mem.put("r2", &["a"], MemNode { container: true, ..MemNode::default() });
    mem.file("r2", &["a", "x"], b"old", 1);
    let out =
        transfer(OpKind::Move, vec![node_path("r", &["a"]).into()], node_path("r2", &[]), &ctx(&mem, Resolution::Skip));
    assert!(out.errors.is_empty(), "{}", out.errors_text());
    assert_eq!(mem.get("r2", &["a", "x"]).unwrap().bytes, b"old");
    assert!(mem.get("r", &["a", "x"]).is_some() && mem.get("r", &["a", "y"]).is_none());
    // Keep both names the new one beside the old one.
    let out = transfer(
        OpKind::Copy,
        vec![node_path("r", &["a", "x"]).into()],
        node_path("r2", &["a"]),
        &ctx(&mem, Resolution::KeepBoth),
    );
    assert!(out.errors.is_empty(), "{}", out.errors_text());
    assert_eq!(mem.get("r2", &["a", "x (2)"]).unwrap().bytes, b"1");
}

#[test]
fn a_cancelled_copy_leaves_nothing_on_either_side() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("f.bin");
    fs::write(&file, vec![7u8; 3 << 20]).unwrap();
    let control = Control::new();
    let mem = Arc::new(Mem { cancel: Some(control.clone()), ..Arc::try_unwrap(Mem::new(false)).ok().unwrap() });
    let out = transfer_with(OpKind::Copy, vec![file], node_path("r", &[]), &ctx(&mem, Resolution::Skip), &control);
    assert!(out.cancelled || control.is_cancelled());
    assert!(mem.get("r", &["f.bin"]).is_none());
    assert!(mem.logged().iter().any(|l| l.starts_with("discarded")), "{:?}", mem.logged());
    // Out of a node: no temporary file stays.
    let into = dir.path().join("into");
    fs::create_dir(&into).unwrap();
    let control = Control::new();
    let mem = Arc::new(Mem { cancel: Some(control.clone()), ..Arc::try_unwrap(Mem::new(false)).ok().unwrap() });
    mem.file("r", &["n.bin"], b"0123456789", 1);
    transfer_with(OpKind::Copy, vec![node_path("r", &["n.bin"]).into()], &into, &ctx(&mem, Resolution::Skip), &control);
    assert_eq!(fs::read_dir(&into).unwrap().count(), 0);
}

#[test]
fn a_container_does_not_go_into_itself_and_a_node_without_contents_is_refused() {
    let mem = Mem::new(false);
    mem.put("r", &["a"], MemNode { container: true, ..MemNode::default() });
    mem.put("r", &["a", "b"], MemNode { container: true, ..MemNode::default() });
    let out = transfer(
        OpKind::Copy,
        vec![node_path("r", &["a"]).into()],
        node_path("r", &["a", "b"]),
        &ctx(&mem, Resolution::Skip),
    );
    assert_eq!(out.errors.len(), 1, "{}", out.errors_text());
    let out = transfer(
        OpKind::Copy,
        vec![node_path("r", &["missing"]).into()],
        node_path("r2", &[]),
        &ctx(&mem, Resolution::Skip),
    );
    assert_eq!(out.errors.len(), 1);
}

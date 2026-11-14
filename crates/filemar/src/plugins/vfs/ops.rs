//! The operations the user starts on a plugin's nodes: activate, rename, delete, create, copy and move inside one
//! root. Each is a job of the nodes' plugin ([`NodeOp::ask`]) that a worker waits for – as long as the plugin
//! needs: a wait longer than a moment shows in the status bar, and an operation whose plugin reports progress has
//! a card among the file operations with Pause and Cancel ([`super::super::waits`]). The plugin's answer ends the
//! operation; the plugin itself says what changed in the lists. Nothing here can be undone by filemar.

use super::super::waits::Wait;
use filemar_core::i18n::t;
use filemar_core::{chain, tf, tn, virtual_folder};
use filemar_plugin_host::client::{Address, Answer, Ask, AskWhat, JobControl, JobMsg};
use gpui::App;
use std::path::{Path, PathBuf};
use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;

/// How often a waiting operation looks whether the user paused or cancelled it.
const POLL: Duration = Duration::from_millis(50);

/// One operation on nodes, which are named by their paths.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NodeOp {
    /// What a double click or Enter on `nodes` means (`target`: `ACTIVATE_*`).
    Activate {
        nodes: Vec<PathBuf>,
        target: u32,
    },
    Rename {
        node: PathBuf,
        name: String,
    },
    /// `trash`: into the plugin's trash.
    Delete {
        nodes: Vec<PathBuf>,
        trash: bool,
    },
    Create {
        container: PathBuf,
        node_type: String,
        name: String,
    },
    /// Copies or moves (`moving`) `sources` into the container `target` of their root.
    Transfer {
        sources: Vec<PathBuf>,
        target: PathBuf,
        moving: bool,
    },
}

/// The plugin and the address of the node `path`.
fn address(path: &Path) -> Option<(&str, Address)> {
    let node = virtual_folder::vfs_level(path)?;
    Some((node.plugin, Address { root: node.folder.to_owned(), chain: chain::segment_list(node.argument) }))
}

/// The addresses of `paths` when all are nodes of one root of one plugin, with that plugin and root.
fn addresses(paths: &[PathBuf]) -> Option<(&str, String, Vec<Address>)> {
    let (plugin, first) = address(paths.first()?)?;
    let same = |path: &PathBuf| address(path).filter(|(p, a)| *p == plugin && a.root == first.root).map(|(_, a)| a);
    let nodes = paths.iter().map(same).collect::<Option<Vec<_>>>()?;
    Some((plugin, first.root, nodes))
}

/// Whether `nodes` can go into the container `target`: all of them nodes of its root, none of them the target
/// itself or a container it lies in.
pub fn can_transfer(nodes: &[PathBuf], target: &Path) -> bool {
    let (Some((plugin, root, _)), Some((to_plugin, to))) = (addresses(nodes), address(target)) else { return false };
    let inside = |node: &PathBuf| target.to_str().zip(node.to_str()).is_some_and(|(t, n)| chain::rest(n, t).is_some());
    plugin == to_plugin && root == to.root && !nodes.iter().any(|node| node == target || inside(node))
}

impl NodeOp {
    /// The plugin the operation is for and the request; `None` when its nodes are not nodes of one root.
    pub fn ask(&self) -> Option<(String, Ask)> {
        let (plugin, node, what) = match self {
            NodeOp::Activate { nodes, target } => {
                let (plugin, root, nodes) = addresses(nodes)?;
                (plugin, Address::root(&root), AskWhat::Activate { nodes, target: *target })
            }
            NodeOp::Rename { node, name } => {
                let (plugin, node) = address(node)?;
                (plugin, node, AskWhat::Rename { name: name.clone() })
            }
            NodeOp::Delete { nodes, trash } => {
                let (plugin, root, nodes) = addresses(nodes)?;
                (plugin, Address::root(&root), AskWhat::Delete { nodes, trash: *trash })
            }
            NodeOp::Create { container, node_type, name } => {
                let (plugin, node) = address(container)?;
                (plugin, node, AskWhat::Create { node_type: node_type.clone(), name: name.clone() })
            }
            NodeOp::Transfer { sources, target, moving } => {
                let (plugin, to) = address(target)?;
                let (from, root, sources) = addresses(sources)?;
                if from != plugin || root != to.root {
                    return None;
                }
                (plugin, to, AskWhat::Transfer { sources, moving: *moving })
            }
        };
        Some((plugin.to_owned(), Ask { node, what }))
    }

    /// What the operation does, for its card.
    pub fn title(&self) -> String {
        let items = |count: usize| tn!("{} item", "{} items", count);
        match self {
            NodeOp::Activate { nodes, .. } => tf!("Opening {}", items(nodes.len())),
            NodeOp::Rename { name, .. } => tf!("Renaming to “{}”", name),
            NodeOp::Delete { nodes, .. } => tf!("Deleting {}", items(nodes.len())),
            NodeOp::Create { name, .. } => tf!("Creating “{}”", name),
            NodeOp::Transfer { sources, moving: true, .. } => tf!("Moving {}", items(sources.len())),
            NodeOp::Transfer { sources, moving: false, .. } => tf!("Copying {}", items(sources.len())),
        }
    }

    /// Runs the operation and waits for its end: call it from a worker. `Ok`: done, with the node the plugin
    /// answered (the renamed one, the created one) as its path; `Err`: why not, for the user – empty when the user
    /// cancelled it.
    pub fn run(&self) -> Result<Option<PathBuf>, String> {
        let Some((plugin, ask)) = self.ask() else {
            return Err(t("These items do not belong to one plugin.").to_owned());
        };
        let not_running = || tf!("The plugin “{}” is not running.", plugin);
        let client = super::super::providers::client().ok_or_else(not_running)?;
        let (call, answers) = client.job(&plugin, ask);
        let waiting = Wait::operation(&plugin, self.title());
        let mut paused = false;
        loop {
            if waiting.given_up() {
                client.control_job(call, JobControl::Cancel);
                return Err(String::new());
            }
            if waiting.paused() != paused {
                paused = !paused;
                client.control_job(call, if paused { JobControl::Pause } else { JobControl::Resume });
            }
            match answers.recv_timeout(POLL) {
                Ok(JobMsg::Progress(progress)) => waiting.progress(&progress),
                Ok(JobMsg::Answer { answer: Some(Answer::Done), .. }) => return Ok(None),
                Ok(JobMsg::Answer { answer: Some(Answer::Address(node)), .. }) => {
                    return Ok(Some(PathBuf::from(chain::path(&plugin, &node.root, &node.chain))));
                }
                Ok(JobMsg::Answer { answer: Some(Answer::Error(text)), .. }) => return Err(text),
                Ok(JobMsg::Answer { .. }) => return Err(tf!("The plugin “{}” cannot do this.", plugin)),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Err(not_running()),
            }
        }
    }

    /// Runs the operation on a worker; `done` hears its end on the UI thread ([`Self::run`]'s result).
    pub fn start(self, cx: &mut App, done: impl FnOnce(Result<Option<PathBuf>, String>, &mut App) + 'static) {
        let (tx, rx) = futures::channel::oneshot::channel();
        let spawned = std::thread::Builder::new().name("node-op".into()).spawn(move || {
            let _ = tx.send(self.run());
        });
        if let Err(e) = spawned {
            return done(Err(tf!("The operation could not start: {}", e)), cx);
        }
        cx.spawn(async move |cx| {
            if let Ok(result) = rx.await {
                cx.update(|cx| done(result, cx));
            }
        })
        .detach();
    }

    /// [`Self::start`] for an operation whose end shows only when it failed: the reason goes to the status bar.
    pub fn start_reporting(self, cx: &mut App) {
        self.start(cx, |result, _| {
            if let Err(reason) = result
                && !reason.is_empty()
            {
                crate::notice::error(reason);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(plugin: &str, root: &str, ids: &[&str]) -> PathBuf {
        PathBuf::from(chain::path(plugin, root, ids))
    }

    #[test]
    fn an_operation_names_its_nodes_by_their_addresses() {
        let sources = vec![node("p", "db", &["t", "a"]), node("p", "db", &["t", "x/y", "b"])];
        let target = node("p", "db", &["u"]);
        let op = NodeOp::Transfer { sources: sources.clone(), target, moving: true };
        let (plugin, ask) = op.ask().unwrap();
        assert_eq!((plugin.as_str(), ask.node.chain.as_slice()), ("p", &["u".to_owned()][..]));
        let AskWhat::Transfer { sources: sent, moving: true } = ask.what else { panic!("{:?}", ask.what) };
        assert_eq!(sent[1].chain, ["t", "x/y", "b"]);
        let delete = NodeOp::Delete { nodes: sources, trash: false };
        let (_, ask) = delete.ask().unwrap();
        assert_eq!((ask.node.root.as_str(), ask.node.chain.len()), ("db", 0));
    }

    #[test]
    fn nodes_of_two_roots_or_plugins_are_no_operation() {
        let mixed = vec![node("p", "db", &["a"]), node("p", "fs", &["a"])];
        assert_eq!(NodeOp::Delete { nodes: mixed.clone(), trash: false }.ask(), None);
        assert_eq!(NodeOp::Activate { nodes: vec![PathBuf::from("/tmp/x")], target: 0 }.ask(), None);
        let other =
            NodeOp::Transfer { sources: vec![node("p", "db", &["a"])], target: node("q", "db", &[]), moving: false };
        assert_eq!(other.ask(), None);
        assert_eq!(NodeOp::Delete { nodes: Vec::new(), trash: false }.ask(), None);
    }

    #[test]
    fn nodes_go_into_a_container_of_their_root_but_not_into_themselves() {
        let (a, b) = (node("p", "db", &["t", "a"]), node("p", "db", &["t", "b"]));
        assert!(can_transfer(&[a.clone(), b.clone()], &node("p", "db", &["u"])));
        assert!(can_transfer(std::slice::from_ref(&a), &node("p", "db", &[])));
        assert!(!can_transfer(std::slice::from_ref(&a), &a), "into itself");
        assert!(!can_transfer(std::slice::from_ref(&a), &node("p", "db", &["t", "a", "deep"])), "into its own child");
        assert!(!can_transfer(&[a, b], &node("p", "fs", &["u"])), "another root");
        assert!(!can_transfer(&[], &node("p", "db", &[])));
    }
}

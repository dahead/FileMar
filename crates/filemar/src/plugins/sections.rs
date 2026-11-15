//! What the navigation pane shows below a plugin's node (API 0.9) – a section that shows a node's children, and a
//! node the user expanded there: the children are read on a worker like a list reads them, asked for the
//! navigation pane, and come back as entries.

use super::pump::EventSender;
use filemar_plugin_api::abi::{NODE_HAS_CHILDREN, NODE_HIDDEN, PLACE_NAVIGATION};
use filemar_plugin_host::client::{Answer, AskWhat, HostEvent, JobMsg, SidebarEntry};
use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;

/// Most entries of one section.
const MAX_ENTRIES: usize = 1000;
/// How often the worker looks whether filemar still runs the plugin.
const POLL: Duration = Duration::from_millis(250);

/// Reads the children of the node `node` of `plugin` for the navigation pane and hands them over as entries: to
/// its section `section`, else (`None`) as what the pane shows below the expanded node. What is shown stays as it
/// is when the plugin does not list them.
pub fn load(plugin: String, section: Option<String>, node: String, events: EventSender) {
    let spawned = std::thread::Builder::new().name("plugin section".into()).spawn(move || {
        let Some(client) = super::providers::client() else { return };
        let path = std::path::Path::new(&node);
        let Some((_, ask)) =
            super::vfs::jobs::about(path, AskWhat::Children { refresh: false, place: PLACE_NAVIGATION })
        else {
            return;
        };
        let read = super::vfs::jobs::read(&client, &plugin, &node, ask);
        let flag =
            |list: &filemar_plugin_host::client::NodeList, i: usize, flag: u32| u32::from(list.flags(i)) & flag != 0;
        let mut entries: Vec<SidebarEntry> = Vec::new();
        loop {
            let msg = match read.next(POLL) {
                Ok(msg) => msg,
                Err(RecvTimeoutError::Timeout) if super::roots::info(path).is_some() => continue,
                Err(_) => return,
            };
            let JobMsg::Answer { answer, done } = &*msg else { continue };
            match answer {
                Some(Answer::Nodes(list)) => {
                    let room = MAX_ENTRIES - entries.len();
                    // A hidden node shows only with "Hidden items", which the navigation pane does not have.
                    let shown = (0..list.len()).filter(|&i| !flag(list, i, NODE_HIDDEN));
                    entries.extend(shown.take(room).map(|i| {
                        let node_type = list.node_type(i);
                        let icon = super::vfs::types::get(&plugin, node_type).map(|t| t.icon.clone());
                        let mut path = node.clone();
                        for segment in list.chain(i).chain([list.id(i)]) {
                            filemar_core::chain::push(&mut path, segment);
                        }
                        SidebarEntry {
                            label: list.label(i).to_owned(),
                            path,
                            icon: icon.unwrap_or_default(),
                            node_type: node_type.to_owned(),
                            container: list.is_container(i),
                            has_children: flag(list, i, NODE_HAS_CHILDREN),
                            ..SidebarEntry::default()
                        }
                    }));
                }
                // A message instead of children or an error: the node has no children to show.
                Some(Answer::Message { .. } | Answer::Error(_)) => {}
                // No answer (the request ended unanswered): what is shown stays.
                None if entries.is_empty() => return,
                Some(_) | None => {}
            }
            if *done || answer.is_none() {
                break;
            }
        }
        events.send(match section {
            Some(section) => HostEvent::SidebarEntries { plugin, section, entries },
            None => HostEvent::NodeChildren { plugin, node, entries },
        });
    });
    if let Err(e) = spawned {
        eprintln!("filemar: a navigation pane section cannot be read: {e}");
    }
}

//! Navigation pane sections that show the children of a plugin's node (API 0.9): the children are read on a worker
//! like a list reads them and come back as the section's entries.

use super::pump::EventSender;
use filemar_plugin_host::client::{Answer, AskWhat, HostEvent, JobMsg, SidebarEntry};
use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;

/// Most entries of one section.
const MAX_ENTRIES: usize = 1000;
/// How often the worker looks whether filemar still runs the plugin.
const POLL: Duration = Duration::from_millis(250);

/// Reads the children of the node `node` of `plugin` and hands them to its section `section` as entries. The
/// section stays as it is when the plugin does not list them.
pub fn load(plugin: String, section: String, node: String, events: EventSender) {
    let spawned = std::thread::Builder::new().name("plugin section".into()).spawn(move || {
        let Some(client) = super::providers::client() else { return };
        let path = std::path::Path::new(&node);
        let Some((_, ask)) = super::vfs::jobs::about(path, AskWhat::Children { refresh: false }) else { return };
        let read = super::vfs::jobs::read(&client, &plugin, &node, ask);
        let mut entries: Vec<SidebarEntry> = Vec::new();
        loop {
            let msg = match read.next(POLL) {
                Ok(msg) => msg,
                Err(RecvTimeoutError::Timeout) if super::virtual_folders::info(path).is_some() => continue,
                Err(_) => return,
            };
            let JobMsg::Answer { answer, done } = &*msg else { continue };
            match answer {
                Some(Answer::Nodes(list)) => {
                    let room = MAX_ENTRIES - entries.len();
                    // A hidden node shows only with "Hidden items", which the navigation pane does not have.
                    let hidden = filemar_plugin_api::abi::NODE_HIDDEN;
                    let shown = (0..list.len()).filter(|&i| u32::from(list.flags(i)) & hidden == 0);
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
                            ..SidebarEntry::default()
                        }
                    }));
                }
                // A message instead of children, an error or no answer: the node has no children to show.
                Some(Answer::Message { .. } | Answer::Error(_)) | None => {}
                Some(_) => {}
            }
            if *done || answer.is_none() {
                break;
            }
        }
        events.send(HostEvent::SidebarEntries { plugin, section, entries });
    });
    if let Err(e) = spawned {
        eprintln!("filemar: a navigation pane section cannot be read: {e}");
    }
}

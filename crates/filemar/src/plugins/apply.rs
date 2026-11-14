//! Taking the plugin host's events: plugin states, contributions, logs, folder data, call results, crashes. What
//! needs the UI (messages, queries, actions) comes back as a [`Notice`] for [`super::pump`].

use super::{Notice, Plugins, State, providers, virtual_folders};
use filemar_core::settings::PluginOff;
use filemar_plugin_api::abi::{APP_STARTED, EVENT_APP, EVENT_FOLDER};
use filemar_plugin_host::client::{Contribution, Event, HostEvent, LossCause};

impl Plugins {
    /// Takes one event of the host; returns what the user should learn about it.
    pub fn apply(&mut self, event: HostEvent) -> Option<Notice> {
        match event {
            HostEvent::Loaded { plugin } => self.set_state(&plugin, State::Running),
            HostEvent::LoadFailed { plugin, reason } => {
                self.remove_plugin(&plugin);
                self.set_state(&plugin, State::Failed(reason.clone()));
                let text = filemar_core::tf!("The plugin “{}” could not be started: {}", self.name(&plugin), reason);
                return Some(Notice::Status { text, error: true });
            }
            HostEvent::Contributed { plugin, contribution } => return self.contribute(&plugin, contribution),
            HostEvent::Withdrawn { plugin, ids } => {
                self.contributions.withdraw(&plugin, &ids);
                self.view.withdraw(&plugin, &ids);
                self.ui.withdraw(&plugin, &ids);
                self.settings.withdraw(&plugin, &ids);
                self.places.withdraw(&plugin, &ids);
                virtual_folders::remove(&plugin, Some(&ids));
                super::vfs::profiles::remove(&plugin, Some(&ids));
                super::vfs::types::remove(&plugin, Some(&ids));
                super::surfaces::remove(&plugin, Some(&ids));
                self.images_changed |= providers::remove(&plugin, Some(&ids));
                return Some(Notice::Repaint);
            }
            HostEvent::Unloaded { plugin } => {
                self.remove_plugin(&plugin);
                if self.state_of(&plugin) == Some(&State::Running) {
                    self.set_state(&plugin, State::Loading);
                }
                return Some(Notice::Repaint);
            }
            HostEvent::Log { plugin, level, text } => self.push_log(plugin, level, text),
            HostEvent::Status { plugin: _, error, text } => return Some(Notice::Status { text, error }),
            HostEvent::Subscribed { plugin, events } => {
                let new = events & EVENT_FOLDER != 0 && !self.view.subscribers(EVENT_FOLDER).any(|p| p == plugin);
                self.view.subscribe(&plugin, events);
                // filemar is running: a plugin that wants to hear about the start hears it now, once per process.
                if events & EVENT_APP != 0 && self.started.insert(plugin.clone()) {
                    self.send_event(&plugin, Event::App(APP_STARTED));
                }
                return new.then_some(Notice::FolderEvents(plugin));
            }
            HostEvent::FolderData { plugin, data } => {
                self.folders.set(&plugin, data, &self.view);
                return Some(Notice::Repaint);
            }
            HostEvent::FolderPart { plugin, folder, part } => {
                self.folders.update(&plugin, folder, part, &self.view);
                return Some(Notice::Repaint);
            }
            HostEvent::FolderCleared { plugin, folder } => {
                self.folders.clear(&plugin, &folder);
                return Some(Notice::Repaint);
            }
            HostEvent::SidebarEntries { plugin, section, entries } => {
                self.places.set_entries(&plugin, &section, entries, &self.view);
                return Some(Notice::Repaint);
            }
            HostEvent::Waiting { id, plugin, state } => {
                use filemar_plugin_host::client::WaitState;
                match state {
                    WaitState::Shown => {
                        let title = filemar_core::tf!("Waiting for {} …", self.name(&plugin));
                        self.notes.start(super::waits::KEY, id, title, true, true);
                    }
                    WaitState::Card(title) => self.notes.start_operation(super::waits::KEY, id, title),
                    WaitState::Progress(p) => self.notes.update(super::waits::KEY, id, p.fraction as f32, p.item),
                    WaitState::Over => self.notes.end(super::waits::KEY, id),
                }
                return Some(Notice::Repaint);
            }
            HostEvent::NodeChildren { plugin, node, entries } => {
                self.places.set_children(&plugin, &node, entries, &self.view);
                return Some(Notice::Repaint);
            }
            HostEvent::CallDone { call, ok } => return self.call_done(call, ok),
            HostEvent::NodesChanged { plugin, path, added, changed, removed } => {
                // The sections that show the node's children read them again.
                for section in self.places.showing(&plugin, &path) {
                    self.load_section(&plugin, Some(section), Some(path.clone()));
                }
                // So does the navigation pane, where the node is expanded.
                if self.places.shows_children(std::path::Path::new(&path)) {
                    self.load_section(&plugin, None, Some(path.clone()));
                }
                // So do the surfaces that show them.
                super::surfaces::nodes::changed(&plugin, &path);
                return Some(Notice::EntriesChanged { plugin, path, added, changed, removed });
            }
            HostEvent::DescriptionChanged { plugin, path, description: level } => {
                let described = super::vfs::levels::Described {
                    title: level.title,
                    address: level.address,
                    status: level.status,
                    profile: level.profile,
                };
                super::vfs::levels::set(&path, described);
                return Some(Notice::LevelChanged { plugin, path: Some(path), selected: level.selected });
            }
            HostEvent::Query { plugin, query, request } => return Some(Notice::Query { plugin, query, request }),
            HostEvent::QueryDropped { query } => super::queries::dropped(query),
            HostEvent::NotResponding { plugin } => {
                if !self.silent.contains(&plugin) {
                    self.silent.push(plugin);
                }
                return Some(Notice::Repaint);
            }
            HostEvent::Responding { plugin } => {
                self.silent.retain(|who| *who != plugin);
                return Some(Notice::Repaint);
            }
            HostEvent::Action { plugin, action } => return Some(Notice::Action { plugin, action }),
            HostEvent::HostLost { .. } => {
                self.clear_contributions();
                for plugin in &mut self.installed {
                    if plugin.state == State::Running {
                        plugin.state = State::Loading;
                    }
                }
                return Some(Notice::Repaint);
            }
            HostEvent::Disabled { plugin, cause } => {
                self.remove_plugin(&plugin);
                let why = match cause {
                    LossCause::Crash => PluginOff::Crashed,
                    LossCause::Hang => PluginOff::Hung,
                };
                self.set_state(&plugin, State::Off(why));
                return Some(Notice::Disabled { name: self.name(&plugin), id: plugin, cause });
            }
            HostEvent::Idle => return self.host_idle(),
            HostEvent::Stopped { reason } => {
                self.clear_contributions();
                self.set_running_state(State::Stopped(reason.clone()));
                let text = filemar_core::tf!("Plugins are off: {}", reason);
                return Some(Notice::Status { text, error: true });
            }
        }
        None
    }

    /// The user's answer to the bar of `plugin` (`None`: the plugin host), which does not respond: wait on – the
    /// bar comes again when it stays silent as long once more – or give up: the plugin is turned off (the host:
    /// started again).
    pub fn answer_silent(&mut self, plugin: Option<&str>, wait: bool) {
        self.silent.retain(|who| who.as_deref() != plugin);
        match &self.host {
            Some(host) if wait => host.keep_waiting(plugin),
            Some(host) => host.give_up(plugin),
            None => {}
        }
    }

    /// Removes everything `plugin` contributed and the data it set.
    pub(super) fn remove_plugin(&mut self, plugin: &str) {
        self.silent.retain(|who| who.as_deref() != Some(plugin));
        super::queries::drop_reads(Some(plugin));
        self.contributions.remove_plugin(plugin);
        self.view.remove_plugin(plugin);
        self.ui.remove_plugin(plugin);
        self.settings.remove_plugin(plugin);
        self.folders.remove_plugin(plugin);
        self.places.remove_plugin(plugin);
        virtual_folders::remove(plugin, None);
        super::vfs::profiles::remove(plugin, None);
        super::vfs::types::remove(plugin, None);
        super::surfaces::remove(plugin, None);
        super::vfs::levels::forget(plugin);
        super::vfs::kinds::forget(plugin);
        self.notes.remove_plugin(plugin);
        self.images_changed |= providers::remove(plugin, None);
    }

    /// Removes every contribution (the host is gone).
    fn clear_contributions(&mut self) {
        self.silent.clear();
        super::queries::drop_reads(None);
        self.contributions.clear();
        self.view.clear();
        self.ui.clear();
        self.settings.clear();
        self.folders.clear_all();
        self.places.clear();
        virtual_folders::clear();
        super::vfs::profiles::clear();
        super::vfs::types::clear();
        super::surfaces::clear();
        self.notes.progress.clear();
        self.images_changed |= providers::clear();
    }

    /// Reads the children of `node` for `plugin`'s navigation pane section `section` (nothing for a section
    /// whose entries the plugin sets), or (`None`) for the node expanded in the pane.
    fn load_section(&self, plugin: &str, section: Option<String>, node: Option<String>) {
        if let (Some(node), Some(events)) = (node, self.events.clone()) {
            super::sections::load(plugin.to_owned(), section, node, events);
        }
    }

    /// A window expanded the plugin's node `node` in its navigation pane: its children are read – what was read
    /// before shows until then – and are the same in every window.
    pub fn expand_node(&mut self, node: &std::path::Path) {
        let plugin = filemar_core::virtual_folder::plugin_folder(node).map(|f| f.plugin.to_owned());
        if let (Some(plugin), Some(path)) = (plugin, node.to_str()) {
            self.places.want_children(node);
            self.load_section(&plugin, None, Some(path.to_owned()));
        }
    }

    fn contribute(&mut self, plugin: &str, contribution: Contribution) -> Option<Notice> {
        if self.ui.add(plugin, &contribution) {
            return Some(Notice::Repaint);
        }
        match contribution {
            Contribution::Column(c) => self.view.add_column(plugin, c),
            Contribution::Mark(m) => self.view.add_mark(plugin, m),
            Contribution::Icon(i) => self.view.add_icon(plugin, i),
            Contribution::Provider(p) => self.images_changed |= providers::add(plugin, p),
            Contribution::Setting(s) => self.settings.add(plugin, s),
            Contribution::SidebarSection { id, title, node } => {
                let node = Some(node).filter(|n| !n.is_empty());
                self.places.add_section(plugin, id.clone(), title, node.clone());
                self.load_section(plugin, Some(id), node);
            }
            Contribution::NodeType(node_type) => {
                super::vfs::types::set(plugin, node_type);
                return Some(Notice::LevelChanged { plugin: plugin.to_owned(), path: None, selected: Vec::new() });
            }
            Contribution::Field(field) => {
                super::vfs::types::set_field(plugin, &field.id, field.kind, &field.title);
                self.view.add_field(plugin, field);
                return Some(Notice::LevelChanged { plugin: plugin.to_owned(), path: None, selected: Vec::new() });
            }
            Contribution::Surface(surface) => super::surfaces::set(plugin, surface),
            Contribution::Profile(profile) => {
                super::vfs::profiles::set(plugin, profile);
                return Some(Notice::LevelChanged { plugin: plugin.to_owned(), path: None, selected: Vec::new() });
            }
            Contribution::VirtualFolder(v) => {
                let scheme = v.scheme.clone();
                if let Err(owner) = virtual_folders::add(plugin, v) {
                    let text = filemar_core::tf!(
                        "The plugin “{}” cannot use the address scheme “{}”: the plugin “{}” uses it. Turn that plugin off first.",
                        self.name(plugin),
                        scheme,
                        self.name(&owner)
                    );
                    self.push_log(plugin.to_owned(), filemar_plugin_host::client::LogLevel::Warn, text.clone());
                    return Some(Notice::Status { text, error: true });
                }
                return Some(Notice::VirtualFolder(plugin.to_owned()));
            }
            other => {
                self.contributions.add(plugin, other);
                return None;
            }
        }
        Some(Notice::Repaint)
    }
}

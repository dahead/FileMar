//! Selection events for plugins (API 0.5 `EVENT_SELECTION`): every list of the window – each tab's and the second
//! list – is watched by a cheap key (the selection's generation counter, the focused item and the load
//! generation), so the per-frame check is O(lists). A changed selection is told once it rests.

use super::Root;
use crate::list::{FileList, MAX_REPLY_TEXT};
use crate::shared::Shared;
use filemar_plugin_api::abi::{EVENT_SELECTION, PANE_SECOND, PANE_TAB};
use filemar_plugin_host::client::{Event, LogLevel};
use gpui::{App, Context, Entity, EntityId};
use std::time::Duration;

/// A changed selection is told to the plugins once it rests this long.
const SELECTION_REST: Duration = Duration::from_millis(250);

/// [`FileList::selection_key`].
type Key = (u64, Option<u32>, u64);

/// What the plugins last heard about the selections of this window's lists.
#[derive(Default)]
pub(super) struct SeenSelections {
    /// The key of every list seen; a list seen for the first time is recorded without an event.
    lists: Vec<(EntityId, Key)>,
    /// Lists whose change waits to be told.
    changed: Vec<EntityId>,
    /// The rest timer runs.
    pending: bool,
}

impl Root {
    /// Every list of the window with the tab and pane plugins know it by.
    fn plugin_lists(&self) -> impl Iterator<Item = (&Entity<FileList>, u64, u32)> {
        let tabs = self.tabs.tabs.iter().filter_map(|t| t.list.as_ref().map(|l| (l, t.id, PANE_TAB)));
        let active = self.tabs.active_tab().id;
        tabs.chain(self.second.as_ref().map(|s| (&s.list, active, PANE_SECOND)))
    }

    /// Notices selection changes of the window's lists since the last frame.
    pub(super) fn sync_selection_events(&mut self, cx: &mut Context<Self>) {
        let seen = &mut self.plugin_selections;
        let mut count = 0;
        let lists = self.tabs.tabs.iter().filter_map(|t| t.list.as_ref()).chain(self.second.as_ref().map(|s| &s.list));
        for list in lists {
            count += 1;
            let (id, key) = (list.entity_id(), list.read(cx).selection_key());
            match seen.lists.iter_mut().find(|(l, _)| *l == id) {
                Some((_, old)) if *old == key => {}
                Some((_, old)) => {
                    *old = key;
                    if !seen.changed.contains(&id) {
                        seen.changed.push(id);
                    }
                }
                None => seen.lists.push((id, key)),
            }
        }
        if seen.lists.len() > count {
            // A tab or the second list closed.
            let ids: Vec<EntityId> = self.plugin_lists().map(|(l, _, _)| l.entity_id()).collect();
            let seen = &mut self.plugin_selections;
            seen.lists.retain(|(l, _)| ids.contains(l));
            seen.changed.retain(|l| ids.contains(l));
        }
        let seen = &mut self.plugin_selections;
        if seen.changed.is_empty() || seen.pending {
            return;
        }
        seen.pending = true;
        cx.spawn(async move |root, cx| {
            cx.background_executor().timer(SELECTION_REST).await;
            let _ = root.update(cx, |root, cx| root.tell_selections(cx));
        })
        .detach();
    }

    /// The selections rested: the plugins hear each changed one (again later if it changed meanwhile).
    fn tell_selections(&mut self, cx: &mut Context<Self>) {
        self.plugin_selections.pending = false;
        let changed = std::mem::take(&mut self.plugin_selections.changed);
        for (list, tab, pane) in self.plugin_lists() {
            if changed.contains(&list.entity_id()) {
                tell(&self.id, list, tab, pane, cx);
            }
        }
    }
}

fn tell(window: &str, list: &Entity<FileList>, tab: u64, pane: u32, cx: &App) {
    let plugins = &Shared::get(cx).plugins;
    let Ok((count, info)) = list.read(cx).plugin_selection_event() else {
        // Too large for one message: the plugins learn why in their log (`get_selection` fails the same way).
        let text = format!("EVENT_SELECTION: not sent, more than {} MB of paths", MAX_REPLY_TEXT >> 20);
        plugins.log_subscribers(EVENT_SELECTION, LogLevel::Warn, &text);
        return;
    };
    let event = Event::Selection {
        window: window.to_owned(),
        tab,
        pane,
        folder: info.folder,
        count: count as u64,
        paths: info.paths,
        focused: info.focused,
    };
    plugins.selection_changed(&event);
}

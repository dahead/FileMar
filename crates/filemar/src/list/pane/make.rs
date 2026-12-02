//! A tab's list and its pane are made together: the pane owns the foreground task that wakes on the workers and the
//! observer of the settings, so both reach the list through the pane. The list's workers send into the list's pump;
//! the views' workers send into the pane's channel, whose messages go straight to the pane's views (decision 11).

use super::ListPane;
use crate::app_state::settings_store::SettingsStore;
use crate::list::FileList;
use crate::list::loader::Wake;
use crate::list::view_states::ViewStates;
use filemar_view::view_host::ViewHost;
use filemar_view::view_link::ViewLink;
use futures::StreamExt as _;
use gpui::{App, AppContext as _, Context, Entity};
use std::sync::Arc;
use std::sync::mpsc::channel;

impl ListPane {
    /// A new list in its pane; `setup` runs on the pane before it is handed out (the tab's look, the first folder).
    pub(crate) fn make(
        host: &'static dyn ViewHost,
        cx: &mut App,
        setup: impl FnOnce(&mut ListPane, &mut Context<ListPane>),
    ) -> Entity<ListPane> {
        cx.new(|cx| {
            let (tx, mut wakes) = futures::channel::mpsc::unbounded::<()>();
            let wake: Wake = Arc::new(move || {
                let _ = tx.unbounded_send(());
            });
            // Wake-ups that piled up merge.
            let pump = cx.spawn(async move |pane, cx| {
                while wakes.next().await.is_some() {
                    while wakes.try_recv().is_ok() {}
                    if pane.update(cx, |p: &mut ListPane, cx| p.receive(cx)).is_err() {
                        break;
                    }
                }
            });
            // The views' workers send to the pane, which hands each message to the view it is addressed to.
            let (view_send, view_msgs) = channel();
            let views_link = ViewLink::new(view_send, wake.clone());
            let settings = SettingsStore::read(cx).clone();
            let list = cx.new(|cx| FileList::new(&settings, host, wake, views_link, cx));
            // Settings changed elsewhere (menu, other windows): sort order, hidden items, columns, zoom, the look.
            cx.observe_global::<SettingsStore>(|pane, cx| {
                pane.with_list(cx, |l, views, cx| {
                    l.sync_settings(views, cx);
                    cx.notify();
                });
            })
            .detach();
            let views = ViewStates::new(filemar_view::registry::registry());
            let mut pane = ListPane { list, views, view_msgs, _pump: pump };
            setup(&mut pane, cx);
            pane
        })
    }

    /// Takes what the workers delivered: the list's results first, then the views' messages.
    fn receive(&mut self, cx: &mut Context<Self>) {
        self.with_list(cx, |l, views, cx| l.receive(views, cx));
        let mut any = false;
        while let Ok(envelope) = self.view_msgs.try_recv() {
            any = true;
            self.with_list(cx, |l, views, cx| l.view_receive(views, envelope, cx));
        }
        if any {
            self.list.update(cx, |_, cx| cx.notify());
        }
    }
}

//! The list's side of the views' context (`filemar_view::view_cx`): every call into the views goes through
//! [`FileList::with_views`] or [`FileList::read_views`], which make the context and run what the view asked for
//! afterwards: its events, its requests to the list, its repaints.

use super::FileList;
use super::events::ListEvent;
use super::list_info::list_info;
use super::view_states::ViewStates;
use filemar_view::view_cx::{ListRequest, ViewCx, ViewEvent, ViewMut, ViewRead};
use gpui::Context;
use std::time::Duration;

impl From<ViewEvent> for ListEvent {
    fn from(event: ViewEvent) -> Self {
        match event {
            ViewEvent::ContextMenu(p) => Self::ContextMenu(p),
            ViewEvent::OpenInNewTab(place) => Self::OpenInNewTab(place),
            ViewEvent::Opened(paths) => Self::Opened(paths),
            ViewEvent::Transfer { kind, sources, read_only, target } => {
                Self::Transfer { kind, sources, read_only, target }
            }
            ViewEvent::Trash { paths, ask } => Self::Trash { paths, ask },
            ViewEvent::AltUsed => Self::AltUsed,
        }
    }
}

impl FileList {
    /// Makes a call into the views: `f` gets the view states, the view context and `cx`; the requests it made run
    /// afterwards. Every call of view code goes through here, and nothing else runs requests.
    pub(super) fn with_views<R>(
        &mut self,
        views: &mut ViewStates,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut ViewStates, &mut ViewMut<'_>, &mut Context<Self>) -> R,
    ) -> R {
        let info = list_info!(self);
        let mut vcx = ViewCx::new(&mut self.core, &info, self.host);
        let result = f(views, &mut vcx, cx);
        let (requests, effects) = vcx.finish();
        // The events first: before the view's call returned they were emitted during it.
        for event in effects.events {
            cx.emit(ListEvent::from(event));
        }
        self.run_requests(views, requests, cx);
        Self::repaint(effects.notify, effects.repaint_after, cx);
        result
    }

    /// The repaint a view asked for, now or after a wait.
    fn repaint(notify: bool, after: Option<Duration>, cx: &mut Context<Self>) {
        if notify {
            cx.notify();
        }
        if let Some(wait) = after {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(wait).await;
                let _ = this.update(cx, |_, cx| cx.notify());
            })
            .detach();
        }
    }

    /// The same for a call that only reads the list (tooltips, anchors, hit tests).
    pub(super) fn read_views<R>(&self, views: &ViewStates, f: impl FnOnce(&ViewStates, &ViewRead<'_>) -> R) -> R {
        self.view_read(|vcx| f(views, vcx))
    }

    /// Calls `f` with the list as the views read it, for painting helpers the list shares with them (icons).
    pub(super) fn view_read<R>(&self, f: impl FnOnce(&ViewRead<'_>) -> R) -> R {
        let info = self.info();
        f(&ViewCx::new(&self.core, &info, self.host))
    }

    /// Runs what a view asked for; the requests of a view call they make run with the same views.
    fn run_requests(&mut self, views: &mut ViewStates, requests: Vec<ListRequest>, cx: &mut Context<Self>) {
        for request in requests {
            match request {
                ListRequest::Navigate { place, reselect } => {
                    self.navigate(views, crate::archive::settle(place), cx);
                    if let Some(names) = reselect {
                        self.browsing.reselect(names);
                    }
                }
                ListRequest::GoUp => self.go_up(views, cx),
                ListRequest::OpenSelected => self.open_selected(views, cx),
                ListRequest::OpenFiles(files) => self.open_files(files),
                ListRequest::SetMode(mode) => self.set_mode(views, mode, cx),
                ListRequest::EditLook(change) => self.edit_look(views, cx, |l| change(&mut l.views)),
                ListRequest::RebuildView => self.rebuild_view(),
                ListRequest::EndTypeAhead => self.interaction.type_ahead_mut().reset(),
                ListRequest::KeepWhileFiltering(kept) => self.finding.set_kept(kept),
            }
        }
    }
}

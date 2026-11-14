//! The cards of the window's small background jobs (`crate::tasks`, e.g. "Copy hash") in the card stack at the
//! bottom of the file list, in the look of the file operations' cards (`crate::ops::look`): the job's text, the
//! current item, a thin progress bar, "Cancel" (ends the job) and ✕ (hides the card; the job goes on and reports in
//! the status bar). The operations on plugins' nodes that report progress stand there too
//! (`crate::plugins::vfs::ops`): what they do, the item they work on, the bar, "Pause" / "Resume" and "Cancel" –
//! both go to the plugin as events of the operation's job.

use super::Root;
use crate::ops::look::{self, Icon};
use crate::ops::progress;
use crate::shared::Shared;
use crate::tasks::Tasks;
use crate::theme::Palette;
use crate::widgets::Tooltip;
use filemar_core::i18n::t;
use gpui::{
    AnyElement, BorrowAppContext as _, Context, EntityId, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div,
};

impl Root {
    /// The cards of the jobs of this window's lists (empty while there is none).
    pub(super) fn task_cards(&self, p: &'static Palette, reduced: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if !Tasks::tick(cx) {
            return Vec::new();
        }
        let mut lists: Vec<EntityId> =
            self.tabs.tabs.iter().filter_map(|t| t.list.as_ref().map(|l| l.entity_id())).collect();
        lists.extend(self.second.as_ref().map(|s| s.list.entity_id()));
        let mut cards = Vec::new();
        for task in cx.global::<Tasks>().list.iter().filter(|t| !t.hidden && lists.contains(&t.list)) {
            let id = task.id;
            let cancelled = task.control.is_cancelled();
            let fraction = task.progress.fraction();
            let current = if cancelled {
                t("Cancelling …").to_owned()
            } else {
                task.progress.current.lock().map(|c| c.clone()).unwrap_or_default()
            };
            let cancel = (!cancelled).then(|| {
                look::button(("task-cancel", id), t("Cancel"), false, p).on_click(cx.listener(move |_, _, _, cx| {
                    Tasks::cancel(id, cx);
                    cx.notify();
                }))
            });
            let hide = look::icon_button(("task-hide", id), Icon::Close, p)
                .tooltip(Tooltip::text(t("Hide; the task goes on")))
                .on_click(cx.listener(move |_, _, _, cx| {
                    Tasks::hide(id, cx);
                    cx.notify();
                }));
            let title = div().truncate().child(task.title.clone());
            let header =
                look::header(look::icon_cell(Icon::Other, p.text_secondary), title, look::sub(p).child(current))
                    .children(cancel)
                    .child(hide);
            let bar = progress::bar(&task.glide, fraction.is_none(), 4.0, p, reduced);
            cards.push(look::card(p).child(header).child(look::indented().child(bar)).into_any_element());
        }
        cards
    }

    /// The cards of the operations on plugins' nodes, in the window the user works in.
    pub(super) fn node_op_cards(&self, p: &'static Palette, reduced: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if crate::windows::Windows::get(cx).focus_order.last().is_some_and(|id| *id != self.id) {
            return Vec::new();
        }
        let mut cards = Vec::new();
        for card in Shared::get(cx).plugins.notes.operations() {
            let (id, paused) = (card.id, card.paused);
            let current = match (card.cancelled, paused) {
                (true, _) => t("Cancelling …").to_owned(),
                (false, true) => t("Paused").to_owned(),
                (false, false) => card.text.clone(),
            };
            let buttons = (!card.cancelled).then(|| {
                let label = if paused { t("Resume") } else { t("Pause") };
                let pause =
                    look::button(("node-op-pause", id), label, false, p).on_click(cx.listener(move |_, _, _, cx| {
                        cx.update_global::<Shared, _>(|s, _| s.plugins.pause_operation(id, !paused));
                        cx.notify();
                    }));
                let cancel = look::button(("node-op-cancel", id), t("Cancel"), false, p).on_click(cx.listener(
                    move |_, _, _, cx| {
                        cx.update_global::<Shared, _>(|s, _| s.plugins.cancel_progress(crate::plugins::waits::KEY, id));
                        cx.notify();
                    },
                ));
                [pause, cancel]
            });
            let icon = if paused { Icon::Pause } else { Icon::Other };
            let title = div().truncate().child(card.title.clone());
            let header = look::header(look::icon_cell(icon, p.text_secondary), title, look::sub(p).child(current))
                .children(buttons.into_iter().flatten());
            let bar = progress::bar(&card.glide, card.fraction.is_none() && !paused, 4.0, p, reduced);
            cards.push(look::card(p).child(header).child(look::indented().child(bar)).into_any_element());
        }
        cards
    }
}

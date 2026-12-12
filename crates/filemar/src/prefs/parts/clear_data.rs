//! The state of "Clear data" on the settings page: the kinds of kept data this system offers, the ones chosen, and
//! the last result. Clearing runs in the app's `kept_data`; its answer comes back as a [`Msg::Cleared`].

use super::super::msg::Msg;
use crate::kept_data::{self, ClearFailure};
use filemar_core::kept_data::{KeptChoice, KeptData};
use filemar_i18n::{t, tf};
use filemar_ui_base::notice::{Notice, Shown};
use futures::channel::mpsc::UnboundedSender;
use gpui::App;

pub(crate) struct ClearData {
    /// The kinds this system offers, in the order they are listed.
    offered: Vec<KeptData>,
    choice: KeptChoice,
    /// The worker removes files.
    running: bool,
    /// The last result.
    message: Option<Shown>,
}

impl Default for ClearData {
    fn default() -> Self {
        let offered = kept_data::offered();
        let choice = KeptChoice::at_first(offered.iter().copied());
        ClearData { offered, choice, running: false, message: None }
    }
}

impl ClearData {
    pub(crate) fn offered(&self) -> &[KeptData] {
        &self.offered
    }

    pub(crate) fn chosen(&self, kind: KeptData) -> bool {
        self.choice.has(kind)
    }

    pub(crate) fn any_chosen(&self) -> bool {
        !self.choice.is_empty()
    }

    pub(crate) fn toggle(&mut self, kind: KeptData) {
        self.choice.toggle(kind);
        self.message = None;
    }

    /// The worker removes files.
    pub(crate) fn busy(&self) -> bool {
        self.running
    }

    /// The last result.
    pub(crate) fn message(&self) -> Option<&Shown> {
        self.message.as_ref()
    }

    /// Clears the chosen kinds.
    pub(crate) fn clear_chosen(&mut self, tx: UnboundedSender<Msg>, cx: &mut App) {
        let choice = self.choice.clone();
        self.clear(&choice, tx, cx);
    }

    /// Clears every kind offered, whatever is chosen.
    pub(crate) fn clear_all(&mut self, tx: UnboundedSender<Msg>, cx: &mut App) {
        let all = KeptChoice::all(self.offered.iter().copied());
        self.clear(&all, tx, cx);
    }

    fn clear(&mut self, choice: &KeptChoice, tx: UnboundedSender<Msg>, cx: &mut App) {
        self.message = None;
        self.running = kept_data::clear(choice, move |failures| _ = tx.unbounded_send(Msg::Cleared(failures)), cx);
    }

    /// The worker is through; `failures` names what could not be cleared in full.
    pub(crate) fn done(&mut self, failures: Vec<ClearFailure>) {
        self.running = false;
        let notice = match failures.as_slice() {
            [] => Notice::info(t("clear.done")),
            failures => {
                let lines = failures.iter().map(|f| tf!("clear.failed", t(f.kind.label()), f.error));
                Notice::error(lines.collect::<Vec<_>>().join(" "))
            }
        };
        self.message = Some(notice.shown());
    }
}

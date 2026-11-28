//! The real [`UpdateHost`] of the settings' updates page: the process-wide self-update in `Shared::update`.

use crate::prefs::updates::{UpdateHost, UpdatePhase, UpdateState};
use crate::shared::Shared;
use crate::update::Phase;
use gpui::{App, BorrowAppContext as _};
use std::rc::Rc;

pub(super) struct SharedUpdates;

impl SharedUpdates {
    pub(super) fn shared() -> Rc<dyn UpdateHost> {
        Rc::new(SharedUpdates)
    }
}

impl UpdateHost for SharedUpdates {
    fn state(&self, cx: &App) -> UpdateState {
        let state = Shared::get(cx).update.state();
        let phase = match &state.phase {
            Phase::Idle => UpdatePhase::Idle,
            Phase::Checking => UpdatePhase::Checking,
            Phase::UpToDate => UpdatePhase::UpToDate,
            Phase::Available(r) => UpdatePhase::Available(r.clone()),
            Phase::Downloading { release, done, total } => {
                UpdatePhase::Downloading { release: release.clone(), done: *done, total: *total }
            }
            Phase::Ready { release, .. } => UpdatePhase::Ready { release: release.clone() },
            Phase::Failed { message, release } => {
                UpdatePhase::Failed { message: message.clone(), release: release.clone() }
            }
        };
        UpdateState { phase, checked_at: state.checked_at.clone() }
    }

    fn managed(&self, cx: &App) -> bool {
        Shared::get(cx).update.installation().is_none()
    }

    fn busy(&self, cx: &App) -> bool {
        crate::ops::Operations::get(cx).active_count() > 0
    }

    fn check_now(&self, cx: &mut App) {
        Shared::get(cx).update.check_now();
    }

    fn download(&self, cx: &mut App) {
        Shared::get(cx).update.download();
    }

    fn cancel(&self, cx: &mut App) {
        Shared::get(cx).update.cancel();
    }

    fn skip(&self, cx: &mut App) {
        cx.update_global::<Shared, _>(|s, cx| {
            let mut settings = s.settings.clone();
            s.update.skip(&mut settings);
            s.settings = settings;
            s.save_settings(cx);
        });
    }

    fn install(&self, cx: &mut App) {
        crate::window_list::process(cx).install_update(cx);
    }
}

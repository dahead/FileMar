//! The real [`UpdateHost`] of the settings' updates page: the process-wide self-update ([`Updater`]).

use crate::app_state::settings_store::SettingsStore;
use crate::prefs::{UpdateHost, UpdateState};
use crate::update::Updater;
use gpui::App;
use std::rc::Rc;

pub(super) struct SharedUpdates;

impl SharedUpdates {
    pub(super) fn shared() -> Rc<dyn UpdateHost> {
        Rc::new(SharedUpdates)
    }
}

impl UpdateHost for SharedUpdates {
    fn state(&self, cx: &App) -> UpdateState {
        let state = Updater::get(cx).state();
        UpdateState { phase: state.phase().clone(), checked_at: state.checked_at() }
    }

    fn managed(&self, cx: &App) -> bool {
        Updater::get(cx).installation().is_none()
    }

    fn busy(&self, cx: &App) -> bool {
        crate::ops::Operations::get(cx).tasks().active_count() > 0
    }

    fn check_now(&self, cx: &mut App) {
        Updater::get(cx).check_now();
    }

    fn download(&self, cx: &mut App) {
        Updater::get(cx).download();
    }

    fn cancel(&self, cx: &mut App) {
        Updater::get(cx).cancel();
    }

    fn skip(&self, cx: &mut App) {
        let mut settings = SettingsStore::read(cx).clone();
        Updater::get(cx).skip(&mut settings);
        SettingsStore::change(cx, |s| *s = settings);
    }

    fn install(&self, cx: &mut App) {
        crate::window_list::process(cx).install_update(cx);
    }
}

//! The turning of the page when the list goes to another step of its history: where it leads to comes in from the side
//! the user goes to ([`filemar_ui_base::page_turn`]).

use super::FileList;
use crate::app::views::registry;
use crate::app_state::settings_store::SettingsStore;
use filemar_core::navigation::Heading;
use filemar_ui_base::anim::Motion;
use filemar_ui_base::page_turn::{PageContent, PageFade, PageFrame};
use gpui::{App, Window};

impl FileList {
    /// The list shows another step from now on, reached by going `heading`.
    pub(in crate::list) fn turn_page(&mut self, heading: Heading, cx: &App) {
        if registry().turns_pages(self.core.mode()) {
            self.page.turn(heading, Motion::of(SettingsStore::read(cx)));
        }
    }

    /// How visible the texts around the list that change with its page are.
    pub(crate) fn page_fade(&self) -> PageFade {
        self.page.fade()
    }

    /// The page in this paint.
    pub(super) fn page_frame(&mut self, window: &mut Window, cx: &mut App) -> PageFrame {
        let content = match self.core.shown().view().is_empty() && self.browsing.is_reading() {
            true => PageContent::Awaited,
            false => PageContent::There,
        };
        self.page.frame(content, window, cx)
    }
}

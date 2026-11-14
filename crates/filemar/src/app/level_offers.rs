//! What this window offers while its active list shows a level of a plugin's root (API 0.9, `abi::level`): the
//! commands the level's profile names or takes over – others about the level are hidden in the menus, the command
//! bar, the context menus and the palette, and their shortcuts do nothing –, the titles of the commands taken
//! over, and the plugins' own items that the level shows instead of the usual ones.

use super::Root;
use crate::commands::scope::about_selection;
use crate::commands::{Cmd, Command};
use crate::plugins::ui::{PluginButton, PluginStatusItem, UiContributions};
use crate::plugins::vfs::offers::Offered;
use crate::plugins::vfs::profiles;
use gpui::{App, SharedString};

impl Root {
    /// What the level the active list shows offers; `None` outside a plugin's level.
    pub(super) fn level_offers(&self, cx: &App) -> Option<Offered> {
        let list = self.active_list()?;
        let l = list.read(cx);
        if !l.in_vfs_level() {
            return None;
        }
        Offered::of(l.folder())
    }

    /// Whether `cmd` is shown now in this window's menus, command bar, context menus and palette: ready on this
    /// platform and offered where the active list is.
    pub fn command_shown(&self, cmd: Cmd, cx: &App) -> bool {
        Command::get(cmd).shown() && self.command_offered(cmd, cx)
    }

    /// Whether the place the active list shows offers `cmd` (everywhere but in a plugin's level, every command).
    pub fn command_offered(&self, cmd: Cmd, cx: &App) -> bool {
        self.level_offers(cx).is_none_or(|o| self.offered_by(&o, cmd, cx))
    }

    /// Whether the level of `o` offers `cmd`: named or taken over by its profile, and – unless taken over – with
    /// what the command needs of the shown container.
    pub(super) fn offered_by(&self, o: &Offered, cmd: Cmd, cx: &App) -> bool {
        if !o.offers(cmd) {
            return false;
        }
        if o.takeover(cmd).is_some() {
            return true;
        }
        let Some(list) = self.active_list() else { return true };
        let l = list.read(cx);
        match cmd {
            Cmd::NewFolder => !l.creatable_nodes().is_empty(),
            Cmd::SearchSubfolders | Cmd::SearchContents => l.container_searchable(),
            _ => true,
        }
    }

    /// Whether a command the level's plugin takes over can run: one about the selection while something is
    /// selected, any other always. `None`: `cmd` is not taken over here.
    pub(super) fn takeover_enabled(&self, cmd: Cmd, cx: &App) -> Option<bool> {
        self.level_offers(cx)?.takeover(cmd)?;
        let selected = self.active_list().is_some_and(|l| l.read(cx).has_selection());
        Some(!about_selection(cmd) || selected)
    }

    /// filemar's id of the plugin command that runs in the place of `cmd` in the shown level.
    pub(super) fn takeover_key(&self, cmd: Cmd, cx: &App) -> Option<String> {
        self.level_offers(cx)?.takeover_key(cmd).map(|(key, _)| key)
    }

    /// The title of `cmd` here: the plugin's where it takes the command over and names one, else filemar's.
    pub fn command_text(&self, cmd: Cmd, cx: &App) -> SharedString {
        let title = self.level_offers(cx).and_then(|o| o.takeover_key(cmd)).map(|(_, title)| title);
        match title.filter(|t| !t.is_empty()) {
            Some(title) => title.into(),
            None => Command::get(cmd).text().into(),
        }
    }

    /// The plugins' buttons of the command bar here: in a level the ones its profile names, in that order;
    /// elsewhere those no profile names.
    pub(super) fn command_bar_buttons(&self, ui: &UiContributions, cx: &App) -> Vec<PluginButton> {
        match self.level_offers(cx) {
            Some(o) => {
                let named = o.profile.offers.buttons.iter();
                named.filter_map(|id| ui.command_bar_button(&o.plugin, id)).cloned().collect()
            }
            None => {
                let free = |b: &&PluginButton| !profiles::names(&b.plugin, &b.id, |o| &o.buttons);
                ui.command_bar().filter(free).cloned().collect()
            }
        }
    }

    /// The plugins' status bar items here, chosen like [`Root::command_bar_buttons`].
    pub(super) fn status_items_here(&self, ui: &UiContributions, cx: &App) -> Vec<PluginStatusItem> {
        match self.level_offers(cx) {
            Some(o) => {
                let named = o.profile.offers.status_items.iter();
                named.filter_map(|id| ui.status_item(&o.plugin, id)).cloned().collect()
            }
            None => {
                let free = |s: &&PluginStatusItem| !profiles::names(&s.plugin, &s.id, |o| &o.status_items);
                ui.status_items().iter().filter(free).cloned().collect()
            }
        }
    }

    /// Whether the plugins' own toolbars are shown: not in a level, which shows only its profile's items.
    pub(super) fn plugin_toolbars_shown(&self, cx: &App) -> bool {
        self.level_offers(cx).is_none()
    }
}

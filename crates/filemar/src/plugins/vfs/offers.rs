//! What filemar offers around a level of a plugin's root (API 0.9, `abi::level`): the commands its profile names,
//! those the plugin takes over, and the plugin's own items for the level. Commands about the window, its tabs and
//! filemar itself are always offered (`commands::scope`).

use crate::commands::scope::about_level;
use crate::commands::{Cmd, keymap};
use filemar_plugin_host::client::{Profile, Takeover};
use std::path::Path;
use std::sync::Arc;

/// The offers of one level: its plugin and its profile.
#[derive(Clone, Debug)]
pub struct Offered {
    pub plugin: String,
    pub profile: Arc<Profile>,
}

impl Offered {
    /// The offers of the level `folder`; `None` when it is no level of a running plugin's root.
    pub fn of(folder: &Path) -> Option<Offered> {
        let plugin = filemar_core::virtual_folder::vfs_level(folder)?.plugin.to_owned();
        Some(Offered { plugin, profile: super::profiles::of_level(folder)? })
    }

    /// Whether the level offers `cmd`: a command about the window, or one its profile names or takes over.
    pub fn offers(&self, cmd: Cmd) -> bool {
        if !about_level(cmd) {
            return true;
        }
        let id = keymap::id(cmd);
        let offers = &self.profile.offers;
        offers.commands.contains(&id) || offers.takeovers.iter().any(|t| t.command == id)
    }

    /// The plugin's command that runs in the place of `cmd`.
    pub fn takeover(&self, cmd: Cmd) -> Option<&Takeover> {
        if !about_level(cmd) {
            return None;
        }
        let id = keymap::id(cmd);
        self.profile.offers.takeovers.iter().find(|t| t.command == id)
    }

    /// filemar's id of the plugin's command that runs in the place of `cmd`, and its title in the level (empty:
    /// filemar's).
    pub fn takeover_key(&self, cmd: Cmd) -> Option<(String, String)> {
        let t = self.takeover(cmd)?;
        Some((super::super::registry::command_key(&self.plugin, &t.run), t.title.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use filemar_plugin_host::client::Offers;

    fn offered() -> Offered {
        let takeovers = vec![Takeover { command: "Delete".into(), run: "drop".into(), title: "Drop".into() }];
        let offers = Offers { commands: vec!["Copy".into()], takeovers, ..Offers::default() };
        Offered { plugin: "db".into(), profile: Arc::new(Profile { offers, ..Profile::default() }) }
    }

    #[test]
    fn a_level_offers_window_commands_and_what_its_profile_names_or_takes_over() {
        let o = offered();
        assert!(o.offers(Cmd::NewTab) && o.offers(Cmd::Back), "commands about the window");
        assert!(o.offers(Cmd::Copy) && o.offers(Cmd::Delete));
        assert!(!o.offers(Cmd::Cut) && !o.offers(Cmd::NewFolder));
        assert_eq!(o.takeover_key(Cmd::Delete), Some(("plugin.db.drop".to_owned(), "Drop".to_owned())));
        assert!(o.takeover(Cmd::Copy).is_none());
    }
}

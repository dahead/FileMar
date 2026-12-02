//! What the start does to the process with the settings before the stores exist: the UI language and date format,
//! the default tags, the platform for the commands and the remote hub's SSH agent and redraws.

use filemar_core::settings::Settings;
use std::path::PathBuf;
use std::sync::Arc;

/// Applies `settings` to the process-wide state and connects the remote hub (once, at the start).
pub(crate) fn prepare(settings: &mut Settings, system_language: &str, repaint: filemar_ui_base::worker::Repaint) {
    crate::commands::set_platform();
    apply_global(settings, system_language);
    // The first start names Finder's color tags in the UI language; they are saved with the next change.
    settings.tags.get_or_insert_with(filemar_core::tags::defaults);
    // SFTP logins ask the user's SSH agent; servers coming and going redraw the windows (the navigation pane's
    // Network section).
    filemar_remote::hub().use_agent(Arc::new(SystemAgent));
    filemar_remote::hub().on_change(move || repaint());
}

/// remote's way to the SSH agent: the platform's connection (Linux `SSH_AUTH_SOCK`, Windows the OpenSSH agent's
/// pipe).
struct SystemAgent;

impl filemar_remote::AgentSocket for SystemAgent {
    fn connect(&self) -> std::io::Result<Box<dyn filemar_remote::AgentStream>> {
        Ok(Box::new(filemar_platform::current().network().ssh_agent()?))
    }
}

/// The rsync pairs' local folders (the network monitor tells which are missing).
pub(crate) fn pair_folders(settings: &Settings) -> Vec<PathBuf> {
    let pairs = &settings.cloud.rsync.pairs;
    pairs.iter().filter(|p| !p.local.is_empty()).map(|p| PathBuf::from(&p.local)).collect()
}

/// Settings that live in process-wide state: the UI language and the date format.
pub(crate) fn apply_global(settings: &Settings, system_language: &str) {
    use filemar_i18n::{self as i18n, Language};
    let language = Language::resolve(&settings.language, system_language);
    i18n::set_language(language);
    filemar_fs::listing::set_date_format(filemar_fs::listing::DateFormat::new(&settings.dates, language));
}

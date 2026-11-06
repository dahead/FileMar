//! Running custom commands (`filemar_core::custom_commands`) on the list's selection or folder.

use super::{Async, FileList};
use filemar_core::copy_path::PathStyle;
use filemar_core::custom_commands::CustomCommand;

impl FileList {
    /// The selected items as (path, is folder); empty when nothing is selected (the folder is meant).
    fn custom_targets(&self) -> Vec<(String, bool)> {
        self.sel
            .in_order(&self.view)
            .map(|i| {
                let path = self.item_path(i as usize).to_string_lossy().into_owned();
                (path, self.listing.item(i as usize).is_dir())
            })
            .collect()
    }

    /// Whether `command` can run on the selection (or the shown folder). Items inside a ZIP file have no real path.
    pub fn custom_applies(&self, command: &CustomCommand) -> bool {
        if self.is_read_only() {
            return false;
        }
        let targets = self.custom_targets();
        let items: Vec<(&str, bool)> = targets.iter().map(|(p, d)| (p.as_str(), *d)).collect();
        command.applies_to(&items, PathStyle::native())
    }

    /// Starts `command` for the selection on a worker; errors show in the status bar.
    pub fn run_custom(&self, command: &CustomCommand) {
        let targets = self.custom_targets();
        let folder = self.folder.to_string_lossy().into_owned();
        let items: Vec<(&str, bool)> = targets.iter().map(|(p, d)| (p.as_str(), *d)).collect();
        let env = |var: &str| std::env::var(var).ok();
        let launches = command.launches(&items, &folder, PathStyle::native(), &env);
        let (platform, tx, ctx) = (self.platform, self.async_tx.clone(), self.ctx.clone());
        let (name, elevated) = (command.name.clone(), command.run_as_admin);
        let _ = std::thread::Builder::new().name("custom-command".into()).spawn(move || {
            for launch in launches {
                let dir = std::path::Path::new(&launch.working_dir);
                if let Err(e) = platform.launch(&launch.program, &launch.args, dir, elevated) {
                    let _ = tx.send(Async::Error(filemar_core::tf!("Cannot run “{}”: {}", name, e)));
                    ctx.request_repaint();
                    break;
                }
            }
        });
    }
}

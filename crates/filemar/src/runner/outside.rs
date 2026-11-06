//! Connections to the outside: command lines of later instances (single instance) and the tray icon.
//! A folder from another instance opens as a tab in the most recently used window; no folder opens a new window.

use super::{Runner, UserEvent};
use crate::app::TabBundle;
use filemar_core::session::TabState;
use filemar_platform::{TrayEvent, TraySpec};
use std::path::PathBuf;
use std::sync::Arc;
use winit::event_loop::ActiveEventLoop;

const TRAY_NEW_WINDOW: u32 = 1;
const TRAY_EXIT: u32 = 2;

impl Runner {
    pub(super) fn start_outside_connections(&mut self) {
        if let Some(primary) = self.instance.take() {
            let proxy = self.proxy.clone();
            primary.serve(move |args| {
                let _ = proxy.send_event(UserEvent::Args(args));
            });
        }
        if self.shared.settings.show_tray_icon {
            self.create_tray();
        }
        let proxy = self.proxy.clone();
        if self.bench.is_some() {
            return;
        }
        self.shared.update.start(Box::new(move || {
            let _ = proxy.send_event(UserEvent::RepaintAll);
        }));
        // Windows started hidden (minimized to the tray) must not stay invisible without a tray icon.
        if self.tray.is_none() {
            let hidden: Vec<_> = self.windows.iter().filter(|(_, s)| !s.visible).map(|(id, _)| *id).collect();
            for id in hidden {
                self.show_window(id);
            }
        }
    }

    /// Shows or removes the tray icon after the setting changed. Windows hidden in the tray come back first.
    pub(super) fn sync_tray(&mut self) {
        match (self.shared.settings.show_tray_icon, self.tray.is_some()) {
            (true, false) => self.create_tray(),
            (false, true) => {
                let hidden: Vec<_> = self.windows.iter().filter(|(_, s)| !s.visible).map(|(id, _)| *id).collect();
                for id in hidden {
                    self.show_window(id);
                }
                self.tray = None;
                self.shared.tray = false;
            }
            _ => {}
        }
    }

    /// Starts filemar again with administrator rights (the new process waits for this one to quit, then restores
    /// the saved windows and tabs) and quits; stays when the user declines the prompt.
    pub(super) fn restart_elevated(&mut self, event_loop: &ActiveEventLoop) {
        self.collect_session();
        // Written right here, once: the new process reads it as soon as this one has quit.
        if let Err(e) = self.shared.session.save(&self.shared.config_dir) {
            eprintln!("cannot save the session before restarting: {e}");
            return;
        }
        let Ok(exe) = std::env::current_exe() else { return };
        match self.shared.platform.run_elevated(&exe, filemar_platform::RESTART_SWITCH) {
            Ok(true) => event_loop.exit(),
            Ok(false) => {} // the user declined
            Err(e) => eprintln!("cannot restart with administrator rights: {e}"),
        }
    }

    /// Puts the downloaded update in place of the program, starts it (it waits for this process to quit, then
    /// restores the saved windows and tabs) and quits. On failure the old program stays and the update page says why.
    pub(super) fn install_update(&mut self, event_loop: &ActiveEventLoop) {
        use filemar_core::update;
        let Some((exe, new_exe)) = self.shared.update.ready() else { return };
        self.collect_session();
        if let Err(e) = self.shared.session.save(&self.shared.config_dir) {
            self.shared.update.install_failed(filemar_core::tf!("Cannot save the open tabs: {}", e));
            return;
        }
        if let Err(e) = update::swap(&exe, &new_exe) {
            self.shared.update.install_failed(filemar_core::tf!("Cannot replace the program: {}", e));
            return;
        }
        match std::process::Command::new(&exe).arg(filemar_platform::RESTART_SWITCH).spawn() {
            Ok(_) => event_loop.exit(),
            Err(e) => {
                let _ = update::rollback(&exe, &new_exe);
                self.shared.update.install_failed(filemar_core::tf!("Cannot start the new version: {}", e));
            }
        }
    }

    fn create_tray(&mut self) {
        let Some(icon) =
            filemar_platform::image_util::decode(include_bytes!("../../../../assets/linux/filemar.png"), 64)
        else {
            return;
        };
        let spec = TraySpec {
            tooltip: filemar_core::APP_NAME.to_owned(),
            icon,
            menu: vec![
                (TRAY_NEW_WINDOW, filemar_core::i18n::t("New window").into()),
                (0, String::new()),
                (TRAY_EXIT, filemar_core::i18n::t("Exit").into()),
            ],
        };
        let proxy = self.proxy.clone();
        let on_event = Arc::new(move |event| {
            let _ = proxy.send_event(UserEvent::Tray(event));
        });
        match self.shared.platform.create_tray(spec, on_event) {
            Ok(tray) => {
                self.tray = Some(tray);
                self.shared.tray = true;
            }
            Err(e) => eprintln!("no tray icon: {e}"),
        }
    }

    pub(super) fn on_tray(&mut self, event_loop: &ActiveEventLoop, event: TrayEvent) {
        match event {
            TrayEvent::Activate => {
                let hidden: Vec<_> = self.windows.iter().filter(|(_, s)| !s.visible).map(|(id, _)| *id).collect();
                for id in hidden {
                    self.show_window(id);
                }
                if let Some(&last) = self.order.last() {
                    self.show_window(last);
                }
            }
            TrayEvent::Menu(TRAY_NEW_WINDOW) => self.open_tabs_window(event_loop, home_bundle(), None, None),
            TrayEvent::Menu(TRAY_EXIT) => self.try_exit(event_loop, None),
            TrayEvent::Menu(_) => {}
        }
    }

    /// Command line of a later instance: its folder opens as a tab in the most recently used window.
    pub(super) fn on_args(&mut self, event_loop: &ActiveEventLoop, args: Vec<String>) {
        // The sending instance already made the path absolute and turned a file into its folder.
        let folder = args.iter().find(|a| !a.starts_with("--")).map(PathBuf::from);
        let Some(folder) = folder else {
            self.open_tabs_window(event_loop, home_bundle(), None, None);
            return;
        };
        let target = self.order.last().copied();
        match target.and_then(|id| self.windows.get_mut(&id).map(|s| (id, s))) {
            Some((id, state)) => {
                state.app.open_folder_tab(folder);
                self.show_window(id);
            }
            None => {
                let tab = TabState { path: folder.to_string_lossy().into_owned(), ..Default::default() };
                let bundle = TabBundle { tabs: vec![tab], groups: Vec::new(), active: 0 };
                self.open_tabs_window(event_loop, bundle, None, None);
            }
        }
    }
}

fn home_bundle() -> TabBundle {
    let home = std::env::home_dir().unwrap_or_else(|| PathBuf::from("/"));
    let tab = TabState { path: home.to_string_lossy().into_owned(), ..Default::default() };
    TabBundle { tabs: vec![tab], groups: Vec::new(), active: 0 }
}

//! Starting a player on a thread of the plugin's own: looking at the disc waits for the drive to spin up, which can
//! take longer than a command may run on the plugin's thread (the host would count the plugin as hung).

use crate::player::{self, Disc, Player};
use filemar_plugin_api::Host;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;

/// A player to start on the disc in `drive`.
pub struct Play {
    pub player: Player,
    pub program: PathBuf,
    pub drive: String,
}

pub struct Starter {
    tx: Option<Sender<Play>>,
    thread: Option<JoinHandle<()>>,
}

impl Starter {
    pub fn new(host: Host) -> Result<Starter, String> {
        let (tx, rx) = channel::<Play>();
        let thread = std::thread::Builder::new()
            .name("bluray".into())
            .spawn(move || {
                // Started players, waited for when the next one starts (no zombies; they are never stopped).
                let mut started: Vec<Child> = Vec::new();
                for play in rx {
                    started.retain_mut(|child| matches!(child.try_wait(), Ok(None)));
                    match start(host, &play) {
                        Ok(child) => started.push(child),
                        Err(text) => {
                            host.error(&text);
                            host.show_status(&text, true);
                        }
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Starter { tx: Some(tx), thread: Some(thread) })
    }

    pub fn play(&self, play: Play) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(play);
        }
    }
}

impl Drop for Starter {
    /// Lets the thread finish what it started and joins it: it uses the host, which is gone after the plugin.
    fn drop(&mut self) {
        self.tx = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn start(host: Host, play: &Play) -> Result<Child, String> {
    let tr = |text: &str| host.translate(text);
    let disc = Disc::of(Path::new(&play.drive))
        .ok_or_else(|| tr("“{}” holds neither a Blu-ray nor a video DVD.").replacen("{}", &play.drive, 1))?;
    player::start(play.player, &play.program, disc, &play.drive)
        .map_err(|e| tr("Cannot start {}: {}").replacen("{}", play.player.name(), 1).replacen("{}", &e.to_string(), 1))
}

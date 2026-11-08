//! filemar's Blu-ray plugin: optical drives get a disc icon (navigation pane and This PC), and their context menu
//! offers "Play with mpv" / "Play with VLC" for the players that are installed ([`player`]). A Blu-ray (`BDMV`)
//! or a video DVD (`VIDEO_TS`) in the drive is started in the player; the player runs on its own.

mod icon;
mod player;

use filemar_plugin_api::{Command, DriveKinds, Error, Host, Icon, Invocation, MenuItem, MenuTargets, Plugin};
use player::{Disc, Player};
use std::path::{Path, PathBuf};
use std::process::Child;

const ICON_SIZE: u32 = 64;

struct BluRay {
    host: Host,
    /// The installed players and their programs.
    players: Vec<(Player, PathBuf)>,
    /// Started players, waited for when the next one starts (no zombies; they are never stopped).
    started: Vec<Child>,
}

impl Plugin for BluRay {
    fn load(host: Host) -> Result<Self, String> {
        let players: Vec<(Player, PathBuf)> =
            Player::ALL.into_iter().filter_map(|p| player::find(p).map(|path| (p, path))).collect();
        register(&host, &players).map_err(|e| e.to_string())?;
        match players.is_empty() {
            true => host.info("neither mpv nor VLC found: no play commands"),
            false => {
                let found: Vec<String> = players.iter().map(|(_, path)| path.display().to_string()).collect();
                host.info(&format!("players: {}", found.join(", ")));
            }
        }
        Ok(BluRay { host, players, started: Vec::new() })
    }

    fn invoke(&mut self, invocation: &Invocation<'_>) -> Result<(), String> {
        let tr = |text: &str| self.host.translate(text);
        let (player, program) = self
            .players
            .iter()
            .find(|(p, _)| p.command() == invocation.command())
            .ok_or_else(|| format!("unknown command {:?}", invocation.command()))?;
        let drive = invocation.selection().next().ok_or_else(|| tr("No drive selected."))?;
        let disc = Disc::of(Path::new(drive))
            .ok_or_else(|| tr("“{}” holds neither a Blu-ray nor a video DVD.").replacen("{}", drive, 1))?;
        self.started.retain_mut(|child| matches!(child.try_wait(), Ok(None)));
        let child = player::start(*player, program, disc, drive).map_err(|e| {
            tr("Cannot start {}: {}").replacen("{}", player.name(), 1).replacen("{}", &e.to_string(), 1)
        })?;
        self.started.push(child);
        Ok(())
    }
}

fn register(host: &Host, players: &[(Player, PathBuf)]) -> Result<(), Error> {
    let pixels = icon::disc(ICON_SIZE);
    host.register_icon(&Icon {
        id: "disc",
        width: ICON_SIZE,
        height: ICON_SIZE,
        rgba: &pixels,
        drive_kinds: DriveKinds::OPTICAL,
    })?;
    for (player, _) in players {
        let command = player.command();
        host.register_command(&Command {
            id: command,
            title: player.title(),
            description: "Plays the Blu-ray or DVD in the drive.",
            ..Command::default()
        })?;
        host.register_menu_item(&MenuItem {
            id: player.menu_item(),
            command,
            targets: MenuTargets::DRIVES,
            drive_kinds: DriveKinds::OPTICAL,
            ..MenuItem::default()
        })?;
    }
    Ok(())
}

filemar_plugin_api::export_plugin!(BluRay);

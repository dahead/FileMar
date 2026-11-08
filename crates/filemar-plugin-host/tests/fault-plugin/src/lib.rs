//! Test plugin: commands `ok` (logs "ok" and says so in the status bar), `fail` (fails with an error), `crash`
//! (aborts the host) and `hang` (never returns); context menu entries for `ok` (files and folders, optical drives)
//! and `fail` (folder background). Its storage folder's name picks a fault while loading: `crash-on-load` or
//! `hang-on-load`.
//!
//! API 0.2: a column "Fault" and a mark `txt` ("T", green name) that it gives every `.txt` file of a shown folder,
//! with the status bar text "Fault plugin: <n> text files"; a disc icon for optical drives.

use filemar_plugin_api::{
    Align, Color, Column, Command, DriveKinds, Event, Events, FolderData, Host, Icon, Invocation, Mark, MenuItem,
    MenuTargets, Plugin,
};
use std::time::Duration;

struct Faults {
    host: Host,
}

fn hang() -> ! {
    loop {
        std::thread::sleep(Duration::from_secs(3600));
    }
}

/// A gray disc with a hole, `size` × `size` pixels of straight RGBA.
fn disc(size: u32) -> Vec<u8> {
    let c = size as f32 / 2.0;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let d = ((x as f32 + 0.5 - c).powi(2) + (y as f32 + 0.5 - c).powi(2)).sqrt();
            let alpha = if d <= c - 1.0 && d >= c * 0.18 { 255 } else { 0 };
            let shade = if d < c * 0.45 { 200 } else { 150 };
            rgba.extend_from_slice(&[shade, shade, shade + 30, alpha]);
        }
    }
    rgba
}

fn register(host: &Host) -> Result<(), filemar_plugin_api::Error> {
    for id in ["ok", "fail", "crash", "hang"] {
        let shortcut = if id == "ok" { "ctrl-alt-o" } else { "" };
        host.register_command(&Command { id, title: id, shortcut, ..Command::default() })?;
    }
    for (id, command, targets) in
        [("ok-menu", "ok", MenuTargets::ITEMS), ("fail-menu", "fail", MenuTargets::BACKGROUND)]
    {
        host.register_menu_item(&MenuItem { id, command, targets, ..MenuItem::default() })?;
    }
    let disc_menu = MenuItem {
        id: "ok-disc",
        command: "ok",
        targets: MenuTargets::DRIVES,
        drive_kinds: DriveKinds::OPTICAL,
        ..MenuItem::default()
    };
    host.register_menu_item(&disc_menu)?;
    host.register_column(&Column {
        id: "fault",
        title: "Fault",
        width: 60,
        align: Align::Center,
        ..Column::default()
    })?;
    let txt = Mark {
        id: "txt",
        column: "fault",
        text: "T",
        label: "A text file",
        color: Color::themed(0x2E8B57, 0x7FD99A),
        color_name: true,
    };
    host.register_mark(&txt)?;
    let pixels = disc(48);
    host.register_icon(&Icon { id: "disc", width: 48, height: 48, rgba: &pixels, drive_kinds: DriveKinds::OPTICAL })?;
    host.subscribe(Events::FOLDER)
}

/// Marks the `.txt` files of `folder` (on a thread of its own, as a real plugin would read a folder).
fn mark_text_files(host: Host, folder: String) {
    std::thread::spawn(move || {
        let Ok(entries) = std::fs::read_dir(&folder) else { return };
        let names: Vec<String> = entries
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| n.ends_with(".txt"))
            .collect();
        let marks: Vec<(&str, &str)> = names.iter().map(|n| (n.as_str(), "txt")).collect();
        let status = format!("Fault plugin: {} text files", names.len());
        let _ = host.set_folder_data(&FolderData { folder: &folder, marks: &marks, status: &status });
    });
}

impl Plugin for Faults {
    fn load(host: Host) -> Result<Self, String> {
        match host.storage_dir().file_name().and_then(|n| n.to_str()) {
            Some("crash-on-load") => std::process::abort(),
            Some("hang-on-load") => hang(),
            _ => {}
        }
        register(&host).map_err(|e| e.to_string())?;
        Ok(Faults { host })
    }

    fn invoke(&mut self, invocation: &Invocation<'_>) -> Result<(), String> {
        match invocation.command() {
            "ok" => {
                self.host.info("ok");
                self.host.show_status("The fault plugin ran “ok”.", false);
                Ok(())
            }
            "fail" => Err("failed on purpose".into()),
            "crash" => std::process::abort(),
            "hang" => hang(),
            other => Err(format!("unknown command {other}")),
        }
    }

    fn event(&mut self, event: &Event<'_>) {
        if let Event::Folder { folder, .. } = *event {
            mark_text_files(self.host, folder.to_owned());
        }
    }
}

filemar_plugin_api::export_plugin!(Faults);

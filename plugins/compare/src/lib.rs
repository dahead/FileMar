//! filemar's Compare plugin, built on the general plugin API only:
//!
//! - "Compare the two lists" (View menu) compares the folder of the active tab with the folder of the second list
//!   ([`lists`], [`folders`]): items only on one side, newer, older or different get a mark (a tinted row and the
//!   "Compare" column, which sorts, groups and filters), the status bar gives the totals; "Select differences"
//!   (Edit menu) selects what the other side lacks or has older.
//! - "Compare files" (context menu of files, command palette) compares two selected files byte by byte or by
//!   checksums ([`files_job`], [`files`]).

mod files;
mod files_job;
mod folders;
mod lists;
mod texts;

use filemar_plugin_api::{
    Color, Command, Control, ControlKind, Event, Events, Field, Host, Invocation, Mark, MenuBarMenu, MenuEntry,
    MenuPlace, Plugin,
};
use files_job::FilesJob;
use lists::Lists;

/// The field whose column shows the folder marks.
const COLUMN: &str = "compare";

/// The commands: id, title, description.
const COMMANDS: [(&str, &str, &str); 3] = [
    ("lists", "Compare the two lists", "Mark what differs between the folders of the two lists, or stop marking"),
    ("select", "Select differences", "Select the items the other list's folder lacks or has older"),
    ("files", "Compare files", "Compare two selected files byte by byte or by checksums"),
];

/// The marks: id (as [`folders::Mark::id`]), text, label, color.
const MARKS: [(&str, &str, &str, u32); 4] = [
    ("only-here", "Only here", "No item of this name in the other list's folder", 0x3CA05A),
    ("newer", "Newer", "Modified later than the item in the other list's folder", 0x8A63D2),
    ("older", "Older", "Modified earlier than the item in the other list's folder", 0x8B949E),
    ("different", "Different", "Same time but another size, or a file and a folder of the same name", 0xD29922),
];

struct Compare {
    lists: Lists,
    files: FilesJob,
}

fn register(host: &Host) -> Result<(), filemar_plugin_api::Error> {
    for (id, title, description) in COMMANDS {
        host.register_command(&Command { id, title, description, ..Command::default() })?;
    }
    let entry = |id, command| MenuEntry { id, command, ..MenuEntry::default() };
    host.register_menu_entry(&entry("lists-view", "lists"), MenuPlace::MenuBar(MenuBarMenu::View))?;
    host.register_menu_entry(&entry("select-edit", "select"), MenuPlace::MenuBar(MenuBarMenu::Edit))?;
    host.register_menu_entry(&entry("files-menu", "files"), MenuPlace::Files(&[]))?;
    host.register_field(&Field {
        id: COLUMN,
        title: "Compare",
        description: "How the item differs from the other list's folder",
        width: 90,
        sort: true,
        group: true,
        filter: true,
        ..Field::default()
    })?;
    for (id, text, label, color) in MARKS {
        let mark =
            Mark { id, column: COLUMN, text, label, color: Color::rgb(color), tint_row: true, ..Mark::default() };
        host.register_mark(&mark)?;
    }
    host.define_setting(&Control {
        id: files_job::ASK,
        kind: ControlKind::Check,
        label: "Ask how to compare files",
        hint: "Off: Compare files compares byte by byte right away. On: a dialog offers byte by byte or \
               checksums (SHA-256, SHA-1, MD5, SHA-384, SHA-512).",
        value: "false",
        ..Control::default()
    })?;
    host.subscribe(Events::FOLDER | Events::TAB)
}

impl Plugin for Compare {
    fn load(host: Host) -> Result<Self, String> {
        register(&host).map_err(|e| e.to_string())?;
        Ok(Compare { lists: Lists::start(host)?, files: FilesJob::new(host) })
    }

    fn invoke(&mut self, invocation: &Invocation<'_>) -> Result<(), String> {
        match invocation.command() {
            "lists" => self.lists.toggle()?,
            "select" => self.lists.select_differences(invocation.folder()),
            "files" => self.files.invoke(invocation),
            other => return Err(format!("unknown command {other}")),
        }
        Ok(())
    }

    fn event(&mut self, event: &Event<'_>) {
        match *event {
            Event::Dialog { id, button, .. } => self.files.answered(id, button, event.value(files_job::METHOD)),
            Event::JobCancelled { job } => self.files.cancelled(job),
            // Only while comparing: another folder shown, a change, another tab.
            Event::Folder { folder, .. } if self.lists.comparing() => self.lists.changed(Some(folder.to_owned())),
            Event::Tab { folder, .. } if self.lists.comparing() => self.lists.changed(Some(folder.to_owned())),
            _ => {}
        }
    }
}

filemar_plugin_api::export_plugin!(Compare);

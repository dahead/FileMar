//! What the fault plugin adds to filemar.

use filemar_plugin_api::{
    Align, Button, Color, Command, Control, ControlKind, DriveKinds, Error, Events, Field, FileTypes, Host, Icon, Mark,
    MenuBarMenu, MenuEntry, MenuPlace, StatusItem, Toolbar,
};

/// A gray disc with a hole, `size` × `size` pixels of straight RGBA.
pub fn disc(size: u32) -> Vec<u8> {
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

/// A filled circle of one color.
fn dot(size: u32, rgb: [u8; 3]) -> Vec<u8> {
    let c = size as f32 / 2.0;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let d = ((x as f32 + 0.5 - c).powi(2) + (y as f32 + 0.5 - c).powi(2)).sqrt();
            rgba.extend_from_slice(&[rgb[0], rgb[1], rgb[2], if d <= c - 0.5 { 255 } else { 0 }]);
        }
    }
    rgba
}

const COMMANDS: [(&str, &str); 13] = [
    ("ok", "ok"),
    ("fail", "fail"),
    ("crash", "crash"),
    ("hang", "hang"),
    ("dialogs", "Fault dialogs"),
    ("progress", "Fault progress"),
    ("progress-bar", "Fault status bar progress"),
    ("notify", "Fault notification"),
    ("query", "Fault query"),
    ("navigate", "Fault navigate"),
    ("clipboard", "Fault copy names"),
    ("copy", "Fault copy to storage"),
    ("api", "Fault API call"),
];

/// A field whose column sorts, groups and filters.
fn field(id: &'static str, title: &'static str, width: u32) -> Field<'static> {
    Field { id, title, width, align: Align::Center, sort: true, group: true, filter: true, ..Field::default() }
}

pub fn register(host: &Host) -> Result<(), Error> {
    for (id, title) in COMMANDS {
        let shortcut = if id == "ok" { "ctrl-alt-o" } else { "" };
        host.register_command(&Command { id, title, shortcut, ..Command::default() })?;
    }
    let entry = |id, command| MenuEntry { id, command, ..MenuEntry::default() };
    host.register_menu_entry(&entry("ok-menu", "ok"), MenuPlace::Files(&[]))?;
    host.register_menu_entry(&entry("ok-folders", "ok"), MenuPlace::Folders)?;
    host.register_menu_entry(&entry("fail-menu", "fail"), MenuPlace::Background)?;
    host.register_menu_entry(&entry("ok-disc", "ok"), MenuPlace::Drives(DriveKinds::OPTICAL))?;
    host.register_field(&field("fault", "Fault", 60))?;
    // Per-item values (the name's first letter, from `places::initial`).
    host.register_field(&field("initial", "Initial", 50))?;
    host.register_field(&Field {
        id: "path",
        title: "Path",
        kind: filemar_plugin_api::FieldKind::Path,
        ..Field::default()
    })?;
    let pixels = disc(48);
    host.register_icon(&Icon { id: "disc", width: 48, height: 48, rgba: &pixels, ..Icon::default() })?;
    host.set_drive_icon("disc", DriveKinds::OPTICAL)?;
    let green = dot(16, [0x2E, 0xA0, 0x57]);
    host.register_icon(&Icon { id: "dot", width: 16, height: 16, rgba: &green, ..Icon::default() })?;
    let txt = Mark {
        id: "txt",
        column: "fault",
        text: "T",
        label: "A text file",
        color: Color::themed(0x2E8B57, 0x7FD99A),
        color_name: true,
        overlay: "dot",
        ..Mark::default()
    };
    host.register_mark(&txt)?;
    // A tinted row.
    let e = Mark {
        id: "e",
        column: "fault",
        text: "E",
        label: "Has an e",
        color: Color::rgb(0xC06000),
        tint_row: true,
        ..Mark::default()
    };
    host.register_mark(&e)?;
    register_ui(host)?;
    register_settings(host)?;
    crate::places::register(host)?;
    host.subscribe(Events::FOLDER | Events::SELECTION | Events::TAB | Events::THEME | Events::LANGUAGE | Events::APP)
}

fn register_ui(host: &Host) -> Result<(), Error> {
    host.register_toolbar(&Toolbar { id: "tools", title: "Fault tools" })?;
    for (id, command, icon, label) in [
        ("tb-ok", "ok", "disc", ""),
        ("tb-dialogs", "dialogs", "", "Dialogs"),
        ("tb-progress", "progress", "", "Progress"),
        ("tb-progress-bar", "progress-bar", "", "Status bar"),
        ("tb-query", "query", "", "Query"),
    ] {
        host.register_button(&Button { id, command, toolbar: "tools", icon, label, ..Button::default() })?;
    }
    host.register_button(&Button { id: "cb-ok", command: "ok", icon: "disc", label: "Fault", ..Button::default() })?;
    let entry = |id, command| MenuEntry { id, command, ..MenuEntry::default() };
    host.register_menu_entry(&entry("mb-ok", "ok"), MenuPlace::MenuBar(MenuBarMenu::Go))?;
    host.register_menu_entry(&entry("mb-notify", "notify"), MenuPlace::MenuBar(MenuBarMenu::Help))?;
    let status = StatusItem { id: "state", text: "Fault: idle", tooltip: "Run ok", icon: "dot", command: "ok" };
    host.register_status_item(&status)?;
    let fault = &["fault"][..];
    host.register_icon_provider(&FileTypes { id: "fault-icon", extensions: fault })?;
    host.register_thumbnail_provider(&FileTypes { id: "fault-thumb", extensions: fault })?;
    host.register_preview_provider(&FileTypes { id: "fault-preview", extensions: fault }, false)?;
    host.register_viewer_provider(&FileTypes { id: "fault-viewer", extensions: fault })?;
    host.register_properties_provider(&FileTypes { id: "txt-props", extensions: &["txt"] }, "Fault plugin", false)
}

fn register_settings(host: &Host) -> Result<(), Error> {
    let settings = [
        Control {
            id: "greet",
            kind: ControlKind::Check,
            label: "Greet in notifications",
            value: "true",
            ..Control::default()
        },
        Control {
            id: "name",
            kind: ControlKind::Text,
            label: "Name",
            hint: "Who the notification greets.",
            value: "World",
            ..Control::default()
        },
        Control {
            id: "count",
            kind: ControlKind::Number { range: Some((1.0, 10.0)) },
            label: "Seconds of progress",
            value: "3",
            ..Control::default()
        },
        Control {
            id: "mode",
            kind: ControlKind::Choice(&[("calm", "Calm"), ("loud", "Loud")]),
            label: "Mode",
            value: "calm",
            ..Control::default()
        },
    ];
    for setting in &settings {
        host.define_setting(setting)?;
    }
    Ok(())
}

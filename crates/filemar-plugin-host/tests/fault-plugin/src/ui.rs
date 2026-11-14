//! What the fault plugin adds to filemar.

use filemar_plugin_api::{
    Align, Button, Color, Column, Command, DriveKinds, Error, Events, Host, Icon, Mark, MenuBarItem, MenuBarMenu,
    MenuItem, MenuTargets, Provider, ProviderKind, Setting, SettingKind, StatusItem, Toolbar,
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

pub fn register(host: &Host) -> Result<(), Error> {
    for (id, title) in COMMANDS {
        let shortcut = if id == "ok" { "ctrl-alt-o" } else { "" };
        host.register_command(&Command { id, title, shortcut, ..Command::default() })?;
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
        sort: true,
        group: true,
        filter: true,
        ..Column::default()
    })?;
    // API 0.5: per-item cell texts (the name's first letter, from `places::initial`).
    host.register_column(&Column {
        id: "initial",
        title: "Initial",
        width: 50,
        align: Align::Center,
        sort: true,
        group: true,
        filter: true,
        ..Column::default()
    })?;
    let pixels = disc(48);
    host.register_icon(&Icon { id: "disc", width: 48, height: 48, rgba: &pixels, drive_kinds: DriveKinds::OPTICAL, dark: false })?;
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
    // API 0.5: a tinted row.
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
    host.register_menu_bar_item(&MenuBarItem { id: "mb-ok", command: "ok", menu: MenuBarMenu::Go })?;
    host.register_menu_bar_item(&MenuBarItem { id: "mb-notify", command: "notify", menu: MenuBarMenu::Help })?;
    let status = StatusItem { id: "state", text: "Fault: idle", tooltip: "Run ok", icon: "dot", command: "ok" };
    host.register_status_item(&status)?;
    for (id, kind, extensions, title) in [
        ("fault-icon", ProviderKind::Icon, &["fault"][..], ""),
        ("fault-thumb", ProviderKind::Thumbnail, &["fault"][..], ""),
        ("fault-preview", ProviderKind::Preview, &["fault"][..], ""),
        ("fault-viewer", ProviderKind::Viewer, &["fault"][..], ""),
        ("txt-props", ProviderKind::Properties, &["txt"][..], "Fault plugin"),
    ] {
        host.register_provider(&Provider { id, kind, title, extensions, folders: false })?;
    }
    let settings = [
        Setting {
            id: "greet",
            kind: SettingKind::Bool,
            title: "Greet in notifications",
            default: "true",
            ..Setting::default()
        },
        Setting {
            id: "name",
            kind: SettingKind::Text,
            title: "Name",
            description: "Who the notification greets.",
            default: "World",
        },
        Setting {
            id: "count",
            kind: SettingKind::Number { min: 1.0, max: 10.0 },
            title: "Seconds of progress",
            default: "3",
            ..Setting::default()
        },
        Setting {
            id: "mode",
            kind: SettingKind::Choice(&[("calm", "Calm"), ("loud", "Loud")]),
            title: "Mode",
            default: "calm",
            ..Setting::default()
        },
    ];
    for setting in &settings {
        host.register_setting(setting)?;
    }
    Ok(())
}

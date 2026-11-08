//! Plugins: messages, menus, the plugin settings.

pub(super) static TEXTS: &[(&str, &str)] = &[
    ("Plugins", "Plugins"),
    ("Plugin", "Plugin"),
    ("The plugin “{}” could not be started: {}", "Das Plugin „{}“ konnte nicht gestartet werden: {}"),
    ("“{}” failed: {}", "„{}“ ist fehlgeschlagen: {}"),
    ("“{}” failed.", "„{}“ ist fehlgeschlagen."),
    ("Plugins are off: {}", "Plugins sind aus: {}"),
    ("This plugin command is no longer available.", "Dieser Plugin-Befehl ist nicht mehr verfügbar."),
    (
        "“{}” crashed and was turned off. filemar and the other plugins keep running.",
        "„{}“ ist abgestürzt und wurde ausgeschaltet. filemar und die anderen Plugins laufen weiter.",
    ),
    (
        "“{}” stopped responding and was turned off. filemar and the other plugins keep running.",
        "„{}“ hat nicht mehr reagiert und wurde ausgeschaltet. filemar und die anderen Plugins laufen weiter.",
    ),
    ("A plugin was turned off", "Ein Plugin wurde ausgeschaltet"),
    ("Keep it off", "Ausgeschaltet lassen"),
    ("Turn it on again", "Wieder einschalten"),
];

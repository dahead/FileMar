//! German texts: list (continued), and failures that used to reach the console only.

pub(super) static TEXTS: &[(&str, &str)] = &[
    (
        "Changes in {} do not show by themselves ({}). Refresh the folder to see them.",
        "Änderungen in {} werden nicht von selbst angezeigt ({}). Den Ordner aktualisieren, um sie zu sehen.",
    ),
    (
        "Changes in folders do not show by themselves: the system's watcher is not available ({})",
        "Änderungen in Ordnern werden nicht von selbst angezeigt: Die Überwachung des Systems ist nicht verfügbar ({})",
    ),
    ("The network drive dialog cannot be shown: {}", "Der Netzlaufwerk-Dialog kann nicht angezeigt werden: {}"),
    (
        "Not restarted: the open tabs cannot be saved ({})",
        "Nicht neu gestartet: Die offenen Tabs können nicht gespeichert werden ({})",
    ),
    ("Cannot restart with administrator rights: {}", "Neustart mit Administratorrechten nicht möglich: {}"),
    (
        "The files cannot be put on the clipboard: {}",
        "Die Dateien können nicht in die Zwischenablage gelegt werden: {}",
    ),
    ("Cannot open “{}” with {}: {}", "„{}“ kann nicht mit {} geöffnet werden: {}"),
    ("Cannot open a window: {}", "Es kann kein Fenster geöffnet werden: {}"),
    ("The plugins cannot be read: {}", "Die Plugins können nicht gelesen werden: {}"),
    (
        "The files cannot be dragged to other programs: {}",
        "Die Dateien können nicht in andere Programme gezogen werden: {}",
    ),
    ("Cannot start {} as another user: {}", "{} kann nicht als anderer Benutzer gestartet werden: {}"),
    ("The tray icon cannot be shown: {}", "Das Symbol im Infobereich kann nicht angezeigt werden: {}"),
    ("The settings cannot be saved: {}", "Die Einstellungen können nicht gespeichert werden: {}"),
    (
        "The open tabs and windows cannot be saved: {}",
        "Die offenen Tabs und Fenster können nicht gespeichert werden: {}",
    ),
    ("the file does not exist", "die Datei gibt es nicht"),
    ("no application opens this type of file", "keine Anwendung öffnet diesen Dateityp"),
    ("the system's opener ended with error {}", "das Öffnen durch das System endete mit Fehler {}"),
    ("The system menu cannot be shown: {}", "Das Systemmenü kann nicht angezeigt werden: {}"),
    ("The dropped files cannot be written: {}", "Die abgelegten Dateien können nicht geschrieben werden: {}"),
];

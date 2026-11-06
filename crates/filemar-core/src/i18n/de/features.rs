//! German texts: phase 13 features (path variants, tab sessions, pinned tabs, tools).

pub(super) static TEXTS: &[(&str, &str)] = &[
    // ---- Copy path as
    ("Copy path as", "Pfad kopieren als"),
    ("Folder path", "Ordnerpfad"),
    ("Quoted path", "Pfad in Anführungszeichen"),
    ("File URI", "Datei-URI"),
    ("Path with forward slashes", "Pfad mit Schrägstrichen"),
    // ---- Pinned tabs, tab preview, tab sessions
    ("Pin tab", "Tab anheften"),
    ("Unpin tab", "Tab lösen"),
    ("Pinned tab", "Angehefteter Tab"),
    ("Not opened yet", "Noch nicht geöffnet"),
    ("Loading …", "Wird geladen …"),
    ("… and {} more", "… und {} weitere"),
    ("Tab sessions …", "Tab-Sitzungen …"),
    ("Tab sessions", "Tab-Sitzungen"),
    ("Save the {} tabs of this window as", "Die {} Tabs dieses Fensters speichern als"),
    ("e.g. Project X", "z. B. Projekt X"),
    ("Save", "Speichern"),
    (
        "A session with this name exists and will be replaced.",
        "Eine Sitzung mit diesem Namen existiert und wird ersetzt.",
    ),
    ("No saved tab sessions yet.", "Noch keine gespeicherten Tab-Sitzungen."),
    ("“{}” deleted.", "„{}“ gelöscht."),
    ("{} · saved {}", "{} · gespeichert {}"),
    ("Save current tabs here", "Aktuelle Tabs hier speichern"),
    ("Replace tabs", "Tabs ersetzen"),
    (
        "Closes this window's tabs; they can be reopened",
        "Schließt die Tabs dieses Fensters; sie lassen sich wieder öffnen",
    ),
    ("Add to window", "Zum Fenster hinzufügen"),
    // ---- Recent files
    ("Recent files …", "Zuletzt geöffnete Dateien …"),
    ("Recent file", "Zuletzt geöffnet"),
    ("Recently opened files – type to filter", "Zuletzt geöffnete Dateien – zum Filtern tippen"),
];

//! German texts: phase 14 (command bar, panes and full screen, feature list gaps).

pub(super) static TEXTS: &[(&str, &str)] = &[
    // ---- Command bar
    ("New", "Neu"),
    ("New: folder, text document, tab, window", "Neu: Ordner, Textdokument, Tab, Fenster"),
    ("Sort", "Sortieren"),
    ("View (Ctrl+mouse wheel)", "Ansicht (Strg+Mausrad)"),
    ("Quick filters: size, date, type", "Schnellfilter: Größe, Datum, Typ"),
    ("Add to favorites", "Zu Favoriten hinzufügen"),
    ("Show hidden items", "Ausgeblendete Elemente anzeigen"),
    ("Show or hide the shell", "Shell ein- oder ausblenden"),
    ("Shell menu: open a shell, as a tab, default shell", "Shell-Menü: Shell öffnen, als Tab, Standard-Shell"),
    ("Settings", "Einstellungen"),
    ("Show as a button in the command bar", "Als Schaltfläche in der Befehlsleiste anzeigen"),
    // ---- Panes and full screen
    ("Next pane", "Nächster Bereich"),
    ("Previous pane", "Vorheriger Bereich"),
    ("Full screen with the current tab only", "Vollbild nur mit dem aktuellen Tab"),
    // ---- Open and run
    ("Create shortcut", "Verknüpfung erstellen"),
    ("Open file location", "Dateipfad öffnen"),
    ("Open in terminal", "Im Terminal öffnen"),
    ("{} - Shortcut.lnk", "{} - Verknüpfung.lnk"),
    ("Link to {}", "Verknüpfung mit {}"),
    ("Cannot create a shortcut to “{}”: {}", "Verknüpfung mit „{}“ kann nicht erstellt werden: {}"),
    ("Cannot open a terminal: {}", "Terminal kann nicht geöffnet werden: {}"),
];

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
    ("Resize window", "Fenstergröße ändern"),
    // ---- Open and run
    ("Create shortcut", "Verknüpfung erstellen"),
    ("Open file location", "Dateipfad öffnen"),
    ("Open in terminal", "Im Terminal öffnen"),
    ("{} - Shortcut.lnk", "{} - Verknüpfung.lnk"),
    ("Link to {}", "Verknüpfung mit {}"),
    ("Cannot create a shortcut to “{}”: {}", "Verknüpfung mit „{}“ kann nicht erstellt werden: {}"),
    ("Cannot open a terminal: {}", "Terminal kann nicht geöffnet werden: {}"),
    // ---- Pinned folders
    ("Pinned folders", "Angeheftete Ordner"),
    ("Import pinned folders from Explorer", "Angeheftete Ordner aus Explorer importieren"),
    ("Import bookmarks", "Lesezeichen importieren"),
    ("Shown at the top of the navigation pane.", "Stehen oben im Navigationsbereich."),
    ("No pinned folders found.", "Keine angehefteten Ordner gefunden."),
    ("All of them are pinned already.", "Alle sind schon angeheftet."),
    ("{} folders pinned.", "{} Ordner angeheftet."),
    // ---- Default file manager
    ("Open folders with filemar", "Ordner mit filemar öffnen"),
    (
        "Folders and drives open in filemar instead of the system's file manager. Can be undone at any time.",
        "Ordner und Laufwerke öffnen sich in filemar statt im Dateimanager des Systems. Jederzeit rückgängig zu machen.",
    ),
    ("Could not change the folder association: {}", "Die Ordnerzuordnung konnte nicht geändert werden: {}"),
    ("Open in filemar", "In filemar öffnen"),
];

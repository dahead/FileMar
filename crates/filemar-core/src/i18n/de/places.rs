//! German texts: Settings → Pinned, Favorites and Bookmarks, "Manage …" in the navigation pane.

pub(super) static TEXTS: &[(&str, &str)] = &[
    ("Manage …", "Verwalten …"),
    ("Show in the navigation pane", "Im Navigationsbereich anzeigen"),
    ("Cannot change the bookmarks: {}", "Die Lesezeichen können nicht geändert werden: {}"),
    ("Removed “{}”.", "„{}“ entfernt."),
    // Pinned
    (
        "Explorer's Quick access: removing a folder unpins it in Explorer as well. Explorer keeps the order.",
        "Der Schnellzugriff des Explorers: Entfernen löst den Ordner auch im Explorer. Die Reihenfolge bestimmt der Explorer.",
    ),
    (
        "Shown at the top of the navigation pane. Drag an entry or use the arrows to change the order.",
        "Oben im Navigationsbereich. Zum Ändern der Reihenfolge einen Eintrag ziehen oder die Pfeile verwenden.",
    ),
    ("Unpin from Quick access", "Vom Schnellzugriff lösen"),
    ("No pinned folders.", "Keine angehefteten Ordner."),
    // Favorites
    ("Favorite folders", "Favorisierte Ordner"),
    ("Favorite files", "Favorisierte Dateien"),
    (
        "Add folders and files with “Add to favorites” in their context menu. Drag an entry or use the arrows to change the order.",
        "Ordner und Dateien kommen mit „Zu Favoriten hinzufügen“ in ihrem Kontextmenü hinzu. Zum Ändern der Reihenfolge einen Eintrag ziehen oder die Pfeile verwenden.",
    ),
    ("No favorite folders.", "Keine favorisierten Ordner."),
    ("No favorite files.", "Keine favorisierten Dateien."),
    // Bookmarks
    (
        "The GTK bookmarks, shared with the GTK file dialog and file managers such as Nautilus. Hiding an entry only affects filemar.",
        "Die GTK-Lesezeichen, die sich filemar mit dem GTK-Dateidialog und Dateimanagern wie Nautilus teilt. Ausblenden wirkt nur in filemar.",
    ),
    ("No bookmarks.", "Keine Lesezeichen."),
    ("Remove bookmark", "Lesezeichen entfernen"),
    // Import and export
    ("Import and export", "Importieren und exportieren"),
    (
        "A plain text file with one path per line. Importing adds what is missing and skips duplicates.",
        "Eine einfache Textdatei mit einem Pfad pro Zeile. Beim Importieren kommt hinzu, was fehlt; Doppelte werden übersprungen.",
    ),
    ("Import …", "Importieren …"),
    ("Export …", "Exportieren …"),
    ("{} entries saved to {}", "{} Einträge gespeichert unter {}"),
    ("The file lists no paths.", "Die Datei enthält keine Pfade."),
    ("All of them are in the list already.", "Alle stehen schon in der Liste."),
    ("{} entries added.", "{} Einträge hinzugefügt."),
    ("{} entries added, {} were in the list already.", "{} Einträge hinzugefügt, {} standen schon in der Liste."),
    ("… {} more", "… {} weitere"),
];

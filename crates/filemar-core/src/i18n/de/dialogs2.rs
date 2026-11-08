//! German texts: dialogs (continued), date formats, the navigation pane's sections and the view buttons.

pub(super) static TEXTS: &[(&str, &str)] = &[
    // Properties
    ("Calculate", "Berechnen"),
    ("Path", "Pfad"),
    ("Capacity", "Kapazität"),
    ("Used space", "Belegter Speicher"),
    ("Free space", "Freier Speicher"),
    ("Collapse", "Zuklappen"),
    ("Accessed", "Letzter Zugriff"),
    ("Changed", "Geändert (Metadaten)"),
    ("Summary", "Übersicht"),
    ("Previous", "Zurück"),
    ("Next", "Weiter"),
    ("{} of {}", "{} von {}"),
    // Dates
    ("Date accessed", "Letzter Zugriff"),
    ("Date changed", "Änderungsdatum (Metadaten)"),
    ("Dates and times", "Datum und Uhrzeit"),
    ("Date format", "Datumsformat"),
    ("ISO (2026-11-06 14:33)", "ISO (2026-11-06 14:33)"),
    ("Short (language format)", "Kurz (Format der Sprache)"),
    ("Long (language format)", "Lang (Format der Sprache)"),
    ("Relative (5 min ago, Yesterday)", "Relativ (vor 5 Min., Gestern)"),
    ("Custom pattern", "Eigenes Muster"),
    ("Pattern", "Muster"),
    (
        "chrono / strftime codes: %Y year, %m month, %d day, %H hour, %M minute, %S second, %a weekday.",
        "chrono-/strftime-Codes: %Y Jahr, %m Monat, %d Tag, %H Stunde, %M Minute, %S Sekunde, %a Wochentag.",
    ),
    ("This pattern is not valid; ISO dates are shown.", "Dieses Muster ist ungültig; Datumsangaben erscheinen in ISO."),
    ("Show seconds", "Sekunden anzeigen"),
    ("Example", "Beispiel"),
    ("Just now", "Gerade eben"),
    ("{} min ago", "vor {} Min."),
    // Navigation pane
    ("Navigation pane sections", "Abschnitte des Navigationsbereichs"),
    (
        "Right-click a section header in the navigation pane for the same choices.",
        "Dieselben Optionen gibt es per Rechtsklick auf eine Abschnittsüberschrift im Navigationsbereich.",
    ),
    ("Sections", "Abschnitte"),
    ("Hide “{}”", "„{}“ ausblenden"),
    ("Pin to Quick access", "An Schnellzugriff anheften"),
    ("Unpin from Quick access", "Vom Schnellzugriff lösen"),
    ("Cannot pin {}: {}", "{} kann nicht angeheftet werden: {}"),
    ("Cannot unpin {}: {}", "{} kann nicht gelöst werden: {}"),
    // Command bar
    ("Command bar", "Befehlsleiste"),
    // File operations panel
    ("Show details", "Details anzeigen"),
    ("Hide details", "Details ausblenden"),
    ("Expand", "Aufklappen"),
    ("Show the file operations", "Dateioperationen anzeigen"),
    ("Close the file operations panel when everything is done", "Dateioperationen schließen, wenn alles fertig ist"),
    (
        "A short moment after the last operation ends; it stays open after errors or while the pointer is on it.",
        "Kurz nach dem Ende der letzten Operation; bei Fehlern oder solange der Mauszeiger darauf ist, bleibt es offen.",
    ),
];

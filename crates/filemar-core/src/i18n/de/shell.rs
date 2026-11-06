//! German texts: shell.

pub(super) static TEXTS: &[(&str, &str)] = &[
    // ---- Terminal area (Copy, Paste and the session commands are in `commands`)
    ("Show shells beside the list", "Shells neben der Liste anzeigen"),
    ("Show shells below the list", "Shells unter der Liste anzeigen"),
    ("New shell (right-click: choose)", "Neue Shell (Rechtsklick: auswählen)"),
    ("Hide shells  {}", "Shells ausblenden  {}"),
    // ---- Shell menu
    ("Open shell", "Shell öffnen"),
    ("Open shell as tab", "Shell als Tab öffnen"),
    ("Default shell", "Standard-Shell"),
    // ---- Messages in the terminal
    ("No shell found.", "Keine Shell gefunden."),
    ("Could not start {}: {}", "{} konnte nicht gestartet werden: {}"),
    ("Could not read the shell's output.", "Die Ausgabe der Shell konnte nicht gelesen werden."),
    ("Move shell to folder tab", "Shell in Ordner-Tab verschieben"),
    ("Open shell as other user …", "Shell als anderer Benutzer öffnen …"),
    ("Restart filemar as administrator", "filemar als Administrator neu starten"),
];

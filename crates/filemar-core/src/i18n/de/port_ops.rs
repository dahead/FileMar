//! German texts added by the GPUI port (ops area).

pub(super) static TEXTS: &[(&str, &str)] = &[
    ("Close (the operations keep running)", "Schließen (die Vorgänge laufen weiter)"),
    (
        "Items in a ZIP file: copy them (Ctrl+C) or use Extract.",
        "Elemente in einer ZIP-Datei: kopieren (Strg+C) oder Entpacken verwenden.",
    ),
    ("The clipboard could not be read", "Die Zwischenablage konnte nicht gelesen werden"),
    ("… {} more (Copy shows all)", "… {} weitere (Kopieren liefert alle)"),
    ("Target folder not found", "Zielordner nicht gefunden"),
    ("Not supported on this system", "Auf diesem System nicht unterstützt"),
    ("Undo attribute change", "Attributänderung rückgängig machen"),
    ("attribute change", "Attributänderung"),
    ("A rename must stay in the item's folder", "Beim Umbenennen bleibt ein Element in seinem Ordner"),
    ("7z archives cannot be created", "7z-Archive können nicht erstellt werden"),
    (
        "Not extracted: it exists or would land outside the target folder",
        "Nicht extrahiert: existiert bereits oder läge außerhalb des Zielordners",
    ),
    ("Compressing {} into “{}”", "{} wird in „{}“ komprimiert"),
    ("Compressed {} into “{}”", "{} in „{}“ komprimiert"),
    ("Extracting {}", "{} wird extrahiert"),
    ("Extracted {}", "{} extrahiert"),
    ("Creating “{}”", "„{}“ wird erstellt"),
    ("Creating links to {} in “{}”", "Links zu {} werden in „{}“ erstellt"),
    ("Created links to {} in “{}”", "Links zu {} in „{}“ erstellt"),
    ("Renaming {}", "{} wird umbenannt"),
    ("Renamed {}", "{} umbenannt"),
];

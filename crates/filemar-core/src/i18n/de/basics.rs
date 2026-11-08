//! German texts of phase 19 (file manager basics: select by pattern, trash, archives, links, …).

pub(super) static TEXTS: &[(&str, &str)] = &[
    ("Select by pattern …", "Nach Muster auswählen …"),
    ("Deselect by pattern …", "Nach Muster abwählen …"),
    ("Select by pattern", "Nach Muster auswählen"),
    ("Deselect by pattern", "Nach Muster abwählen"),
    ("Select", "Auswählen"),
    ("Deselect", "Abwählen"),
    ("Names matching", "Namen, die passen auf"),
    (
        "Separate several patterns with “;”. * stands for any text, ? for one character.",
        "Mehrere Muster mit „;“ trennen. * steht für beliebigen Text, ? für ein Zeichen.",
    ),
    ("No item in this folder matches.", "Kein Element in diesem Ordner passt."),
    ("1 item matches.", "1 Element passt."),
    ("{} items match.", "{} Elemente passen."),
    ("Link target", "Linkziel"),
    ("Open link target", "Linkziel öffnen"),
    ("The link target “{}” does not exist.", "Das Linkziel „{}“ existiert nicht."),
];

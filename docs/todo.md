# Todos filemar

Offene Vorhaben. Die Nummern bleiben fest: Erledigtes wird entfernt, die übrigen Punkte behalten ihre Nummer.

## 1. Gruppieren in allen Standardansichten

- **Mitlaufender Kopf** (zurückgestellt): eine Angabe der aktuellen Gruppe am oberen Rand, wenn der sichtbare Bereich
  mitten in einer Gruppe beginnt.

## 2. Ansicht für Videoordner

- **Hardware-Dekodierung:** auf beiden Systemen aus (Linux: ffmpeg in der bwrap-Sandbox der Thumbnailer, die die
  Grafikgeräte nicht durchreicht; Windows: Media Foundation in Software); zu messen, ob sie sich lohnt.

## 3. Ansicht für Audioordner

- **Spektrum:** vorerst keines (entschieden am 2026-12-11). Es kommt höchstens später als zweiter Modus neben der
  Wellenform in Frage; darüber wird entschieden, wenn der Autor die Wellenform im laufenden Programm gesehen hat.
- **WMA und Opus:** bestätigt am 2026-12-11: kein zweiter Decoder, solange die Formate beim Benutzen nicht fehlen.
  Fehlen sie, kommt ein zweiter Decoder dazu (unter Windows der Source Reader von Media Foundation im Platform-Crate),
  und der Nutzer wählt den Decoder in den Einstellungen.

## 5. Eigene Befehle als Knöpfe auf einer Benutzerleiste

Die eigenen Befehle (Werkzeuge → eigene Befehle) stehen als Knöpfe auf einer eigenen Leiste des Nutzers, die sich
wie die anderen Leisten zeigen und verbergen lässt.

## 7. Favoriten und Tags am Icon

- **Tags in Liste, Details und Kacheln:** dort stehen die Farbpunkte neben dem Namen, weil sie das kleine Icon der
  Zeile verdecken würden. Zu entscheiden, ob sie trotzdem ans Icon sollen.
- **Übrige Spezialansichten:** die Ansichten ohne das Icon der Liste (Landschaft, Metro-Karte, Icicle und andere)
  zeigen den Favoritenstern nicht.

## 9. Spaltenansicht

Später:

- Kontextmenü, Umbenennen und Ziehen aus Eltern- und Vorschauspalten (dort wird bisher nichts markiert).
- Elternspalten in Archiven und auf Servern (jede kostet eine Auflistung; bisher zeigen sie nur die aktive Spalte).

## 14. Kontextmenü aufräumen

- **Später:** in den Einstellungen wählbar, was im Kontextmenü steht und was in „Mehr“ liegt.

## 16. Thumbnails im Voraus erzeugen

Ist „Miniaturansichten im Voraus erstellen" an, entstehen nach den Thumbnails im Bild auch die aller übrigen
gezeigten Dateien. Offen:

- **Start erst mit der ersten Datei im Bild:** die Größe erfährt der Cache aus den Anfragen der Ansicht. Stehen
  oben nur Ordner, beginnt das Vorauserzeugen erst, wenn die erste Datei ins Bild kommt.
- **Neue Dateien:** kommt in einem gezeigten Ordner später eine Datei dazu, entsteht ihr Thumbnail erst, wenn sie
  im Bild ist.
- **Thumbnails wirken nachgeladen** (gemeldet am 2026-12-14): das Vorauserzeugen funktioniert, aber in manchen
  Ordnern sind die Vorschaubilder nicht sofort da, sondern erscheinen wie nachgeladen. Unklar, ob das Lesen der schon
  erzeugten Thumbnails aus dem Cache so lange dauert oder ob doch nicht alle erzeugt wurden; der Nutzer testet noch
  einmal und meldet sich.

## 24. Zufallsauswahl

Eine zufällige Auswahl aus der Liste, z. B. um aus einem Ordner oder aus Suchergebnissen ein paar Dateien
herauszugreifen (Musik, Bilder, Videos).

- Befehl (Menü „Auswahl“ und Befehlspalette): wählt zufällig ein Element oder eine einstellbare Anzahl aus den
  gezeigten Elementen, unter Beachtung von Filter und Suche; erneutes Ausführen würfelt neu.
- Offen: ob Ordner mitzählen oder nur Dateien, und ob es auch „ein zufälliges Element öffnen“ geben soll.

## 26. Befehlsleiste: Filter platzsparender

Noch zu prüfen (gewünscht am 2026-12-14), ob der offene Filter so weniger Breite braucht und die Gruppen seltener
einklappen müssen:

- Das Filterfeld steht rechts, direkt links neben dem Filter-Knopf (bisher: Feld, Chips, Zusammenfassung, Knopf).
- Die Chips Kind, Size, Modified, Type und Tags werden ein Menü, das ein Klick auf das Filtersymbol im Filterfeld
  aufklappt, so wie „Search subfolders“ im Suchfeld.

## 29. Weitere Controls nach maynard

Wie der Text-Input (`gpui_text_input`) sollen allgemeine Controls ohne filemar-Fachlichkeit als eigene Crates nach
maynard (dort committen, dann `make sync-maynard`). Reihenfolge:

1. **Popup-Menü** samt Tastatur-Cursor der Listen-Widgets: statt `Glyph`, `ModeIcon`, `KeyboardShortcut`, `Key`/`Step`
   und filemar-Palette ein Icon-Element, ein Shortcut-Text und eigene Menüfarben und -maße (wie `FieldColors` beim
   Text-Input). Der Text-Input nimmt sein Kontextmenü dann direkt daher statt über den `FieldHost`.
2. **Scroll-Bereich mit Overlay-Scrollbar:** ebenso; der `FieldHost` behält danach nur Farben und Texte.
3. **Fokus und Tab-Stopps** (`Control`, Fokusring erst nach Tastatur, Tab bleibt im Dialog, Hineinscrollen).
4. Offen, erst nach 1–3: Buttons, Checkbox, Toggle, Radio, Slider, Zahlenfeld, auswählbarer Nur-Lese-Text. Bringt
   wenig, solange maynard keine Widget-Bibliothek für andere Programme sein soll; Slider und Zahlenfeld bräuchten
   statt `Bounded` einen allgemeinen Trait, das Dropdown bliebe ein filemar-Adapter über dem Menü.

Lösungen ansehen, eigene bauen: gpui-kit von Longbridge (Apache-2.0) zeigt, wie es gehen kann, mit
`reveal_tab_focus` (Fokus per Tab ins Bild, Scroll-Bereiche von innen nach außen), `focus_trap` und
`positioner`/`popup` (Platzierung am Anker, Umklappen am Fensterrand). Von dort wird kein Code kopiert; maynard bekommt
eine eigene, schlanke Umsetzung (lehnt sie sich an einer Stelle eng an, nennt ein Kommentar die Herkunft). Weder als
Abhängigkeit noch als Kopie passt gpui-kit: es braucht seine eigene GPUI von crates.io, sein `Root` als Fensterwurzel
und sein Theme.

Bleibt in filemar: die Dateiliste und ihre Ansichten (GPUI hat für die Mechanik schon `uniform_list`/`list`), Glyphen,
Key-Kontexte, `FieldHost`, Umbenennfeld, Farbwahl, Modal- und Dialoggröße.

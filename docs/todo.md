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

## 28. Textfeld nach maynard

Das Textfeld (`TextInput`: eine oder mehrere Zeilen, Eingabemethode, Auswahl, Zwischenablage, Undo, Kontextmenü)
liegt nur noch in maynard als eigenes Crate `gpui_text_input`; filemar nutzt es von dort und gibt ihm über eine
Host-Schnittstelle, was es von der App braucht: Farben, das Kontextmenü im Look der App mit übersetzten Texten, die
Scrollleiste mehrzeiliger Felder und das Einblenden in Dialogen beim Fokus per Tastatur. Anlass: ein Klick ins
Umbenennen-Feld erreichte auch die Liste darunter, die dem Feld die Tastatur nahm (behoben, aber nur in der Liste).

- **Phase 1 (filemar):** das Textfeld von filemar lösen, ohne Verhaltensänderung: eigene Typen für Undo/Redo und
  weitergereichte Tasten, Tasten über GPUIs Keystroke, die Host-Schnittstelle (in filemar umgesetzt), die
  Namensteile (F2) beim Umbenennen statt im Feld.
- **Phase 2 (maynard):** das Crate `gpui_text_input` in maynard, nach filemar übernommen (`make sync-maynard`);
  filemars eigene Kopie entfällt.
- **Phase 3 (maynard):** das Feld verbraucht seinen Linksklick selbst; die Liste und der Navigationsbereich prüfen
  nicht mehr selbst, ob ein Klick im Umbenennen-Feld lag.

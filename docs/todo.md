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
   Dazu die Platzierung von Popups:
   - Bisher schiebt `anchored().snap_to_window…` jedes Popup nur ins Fenster: das Dropdown klappt nie nach oben und
     verdeckt am unteren Rand seinen Knopf, Untermenüs rechnen mit der Breite des letzten Frames und GPUIs
     `SwitchAnchor`, die Ränder sind mal 8, mal 4, mal 0.
   - Neu ein Summentyp für die Platzierung, jede Variante mit ihren eigenen Daten (keine Builder-Methoden, die bei der
     anderen Variante nichts tun): **am Punkt** (Kontextmenü an Maus oder Tastaturanker, nur ins Fenster schieben) und
     **neben dem Auslöser** (gewünschte Seite, wenn sie passt, sonst die Gegenseite, sonst die größere; Ausrichtung
     Anfang/Mitte/Ende). Dropdown, Menüleiste und Befehlsleiste: unten, sonst oben. Untermenü: rechts, sonst links,
     am Anfang ausgerichtet. Gemessen wird beim Vorbereiten des Zeichnens mit den echten Maßen des Auslösers.
   - Der Randabstand ist eine benannte Konstante; Fensterrahmen mit Client-Dekoration ziehen ab, wo die Kante nicht
     gekachelt ist.
   - Die Zeichenreihenfolge der verzögerten Ebenen (bisher nackte Prioritäten 1, 2, 3, 10, 11) wird ein eigener
     Ebenen-Typ, ausdrücklich übergeben; ein Popup in einem Dialog liegt über diesem Dialog.
   - Zu prüfen: GPUIs `anchored().attach(bounds, corner)` klappt schon je Achse um und könnte fürs Dropdown reichen.
   - Nicht nötig: Rechts-nach-links, Begrenzung auf einen Teilbereich, Rückmeldung der gewählten Seite.
2. **Scroll-Bereich mit Overlay-Scrollbar:** ebenso; der `FieldHost` behält danach nur Farben und Texte.
   Dazu die Empfängerseite fürs Hineinscrollen:
   - Bisher legt das fokussierte Control ein `Reveal` in einer thread-lokalen Variable ab, und nur der Scroll-Bereich,
     dessen Grenzen die Maske auf 1 px treffen, scrollt, nur senkrecht. Einfache Scroll-Listen (Öffnen mit,
     Tab-Sitzungen, Eigenschaften) und der Slider machen nicht mit.
   - Neu läuft ein Ziel (`bounds` und `clip` als Wertobjekt) den Weg der Tastenverarbeitung vom fokussierten Element
     nach außen: jeder Scroll-Bereich darauf scrollt so wenig wie nötig, auf seinen Achsen, und gibt das Ziel
     beschnitten auf seinen sichtbaren Teil weiter. Verschachtelte Bereiche scrollen so alle, von innen nach außen.
     Liegt der Clip des Ziels nicht im Bereich (Popup in einer verzögerten Ebene), bleibt der Bereich stehen.
   - Der Bereich gibt seine Achsen ausdrücklich an (eigener Typ), statt sie aus dem Kind-Element zu erraten. Die
     Rechnung bleibt `scrolled_into_view` mit Rand.
3. **Fokus und Tab-Stopps** (`Control`, Fokusring erst nach Tastatur, Tab bleibt im Dialog, Hineinscrollen).
   - Hineinscrollen, Senderseite: ausgelöst von einer Navigationstaste (Tab, Pfeile, Pos1/Ende, Bild auf/ab, ohne
     Modifier; ein Enum, einmal aus dem Tastendruck gelesen), wenn sich der Fokus dabei geändert hat, statt von
     „neu fokussiert und letzte Eingabe Tastatur“ beim Vorbereiten des Zeichnens (das trifft auch Fokuswechsel aus dem
     Programm). Das Control trägt in das Ziel seine Grenzen und seinen Clip ein.
   - Fokusfalle: bisher geht `cycle` bis zu 512 Schritte, bis irgendwo im Kontext-Stack „Dialog“ steht (Teilstring;
     zwei Dialoge übereinander unterscheidet das nicht, darum hat der Farbdialog eine eigene Kopie der Schleife). Neu
     ein Typ für die Falle mit ihrem `FocusHandle`: aktiv ist die innerste Falle, die den Fokus enthält; Tab geht
     `focus_next`/`focus_prev` weiter, bis der Fokus wieder in ihr ist, und hört auf, sobald sich ein Tab-Stopp
     wiederholt; ist keiner erreichbar, bekommt die Falle selbst den Fokus. Tab wirkt auch, wenn nichts fokussiert
     ist. Die Richtung ist ein eigenes kleines Enum in maynard (`Step` liegt in `filemar-core`). Keine globale
     Tabelle, in die sich jede Falle in jedem Frame einträgt: der Dialog-Host kennt die offenen Ebenen.
   - Offen, zu entscheiden: wohin der Fokus beim Schließen zurückgeht. Bisher verstreut: Dropdown und Farbwahl geben
     ihn ans vorige Element zurück, Dialoge und Kontextmenüs an die Liste. Wird das ein eigener Typ (vorheriges
     Element oder Liste)?
4. Offen, erst nach 1–3: Buttons, Checkbox, Toggle, Radio, Slider, Zahlenfeld, auswählbarer Nur-Lese-Text. Bringt
   wenig, solange maynard keine Widget-Bibliothek für andere Programme sein soll; Slider und Zahlenfeld bräuchten
   statt `Bounded` einen allgemeinen Trait, das Dropdown bliebe ein filemar-Adapter über dem Menü.

Lösungen ansehen, eigene bauen: gpui-kit von Longbridge (github.com/longbridge/gpui-kit, Apache-2.0) zeigt, wie es gehen
kann, mit `reveal_tab_focus` (Fokus per Tab ins Bild, Scroll-Bereiche von innen nach außen), `focus_trap` und
`positioner`/`popup` (Platzierung am Anker, Umklappen am Fensterrand); daraus stammen die Ideen in den Schritten 1–3.
maynard hat alle GPUI-Funktionen, die dafür gebraucht werden (`last_input_was_keyboard`, `intercept_keystrokes`,
`focus_next`/`focus_prev`, `contains_focused`, `content_mask`, `anchored`). Aus gpui-kit wird kein Code kopiert; maynard
bekommt eine eigene, schlanke Umsetzung (lehnt sie sich an einer Stelle eng an, nennt ein Kommentar die Herkunft). Weder
als Abhängigkeit noch als Kopie passt gpui-kit: es braucht seine eigene GPUI von crates.io, sein `Root` als
Fensterwurzel und sein Theme.

Bleibt in filemar: die Dateiliste und ihre Ansichten (GPUI hat für die Mechanik schon `uniform_list`/`list`), Glyphen,
Key-Kontexte, `FieldHost`, Umbenennfeld, Farbwahl, Modal- und Dialoggröße.

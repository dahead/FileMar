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

## 5. Befehlsleiste aus Gruppen

Die Befehlsleiste besteht aus Gruppen, die sich einzeln zeigen und verbergen lassen. Die weiteren Stufen sind noch
nicht beschlossen; entschieden wird, wenn die Gruppen benutzt sind.

- **Stufe 2, Editor:** eine Seite „Befehlsleiste" in den Einstellungen. Gruppen anlegen, umbenennen, löschen und
  umsortieren; je Gruppe Befehl hinzufügen (jeder Befehl der Registry, auch Menüeinträge wie „Absteigend"),
  entfernen, verschieben, Trenner innerhalb der Gruppe und vor ihr, Beschriftung je Knopf (`ToolbarCaption`: nur Icon
  oder Icon mit Text; bis dahin zeigt jeder Befehlsknopf nur sein Icon), „Zurücksetzen" auf den Standard. Die
  Standardgruppen werden direkt geändert, nicht kopiert. Die Einstellungsdatei nennt Befehle dann mit ihrer
  `CommandId`, die beim Laden einmal in `Cmd` gewandelt wird; das `ToolbarLayout` speichert dann auch die
  Reihenfolge. „Anpassen …" im Menü öffnet die Seite.
- **Stufe 2, Kontextmenü der Leisten** (gewünscht am 2026-12-11, Vorbild Toolbar97 von Jordan Russell und Office):
  ein Rechtsklick auf eine Leiste öffnet ein Menü, in dem sich die Leisten mit Häkchen zeigen und verbergen lassen;
  auf der Befehlsleiste zeigt es auch deren Gruppen mit Häkchen (dieselben Befehle wie „Ansicht → Befehlsleiste")
  und „Anpassen …" für den Editor.
- **Stufe 3, eigene Befehle als Knöpfe:** das Häkchen „Als Knopf zeigen" entfällt, ein eigener Befehl wird wie
  jeder andere in eine Gruppe gelegt; die bisher angehakten bleiben in der Gruppe „Eigene Befehle".
- **Stufe 4, Überlauf:** im schmalen Fenster öffnet ein „»" die abgeschnittenen Befehle als Menü.
- **Stufe 5, zweite Zeile:** nur, wenn sie beim Benutzen fehlt.
- **Icons:** Befehle ohne Glyph zeigen vorerst Text; weitere Glyphen entstehen bei Bedarf.
- **Eigene Menüknöpfe** aus mehreren Befehlen: nicht vorgesehen.

## 7. Favoriten und Tags am Icon

- **Tags in Liste, Details und Kacheln:** dort stehen die Farbpunkte neben dem Namen, weil sie das kleine Icon der
  Zeile verdecken würden. Zu entscheiden, ob sie trotzdem ans Icon sollen.
- **Übrige Spezialansichten:** die Ansichten ohne das Icon der Liste (Landschaft, Metro-Karte, Icicle und andere)
  zeigen den Favoritenstern nicht.

## 9. Spaltenansicht

- **Vorschaubereich beim Betreten:** ob der Wechsel in die Spaltenansicht den Vorschaubereich von sich aus zeigt,
  wenn er gerade verborgen ist (und beim Verlassen wieder verbirgt), oder ob er bleibt, wie der Nutzer ihn mit
  Alt+P gestellt hat.
- **Eigene Breite eines einzelnen Ordners zurücknehmen:** die Breite, die ein Ordner durch Ziehen am Trenner oder
  den Doppelklick darauf bekommen hat (gemerkt je Ordner, die letzten 200), geht für einen einzelnen Ordner nur
  weg, indem man die Spalte genau auf die Standardbreite zieht. Für alle Ordner zugleich: Einstellungen, „Daten
  löschen", „Spaltenbreiten".
- **Leere Mitte bei einer Datei** (gemeldet und entschieden am 2026-12-12): der Streifen hält rechts der aktiven
  Spalte immer eine Spaltenbreite für die Vorschauspalte frei; steht der Cursor auf einer Datei, bleibt dieser Platz
  leer. Der Platz entfällt dann: der Streifen hält nur noch Platz frei, wenn eine Vorschauspalte da ist, und der Rest
  (die Spalten, der Vorschaubereich) nutzt die Breite. Dass der Streifen dadurch rückt, wenn der Cursor zwischen
  Ordnern und Dateien wechselt, ist in Kauf genommen.
- **Seitenspalten ohne Tags, Favoritenstern und Icons der Benutzerordner:** sie zeigen das Icon des Typs, das
  eigene Icon der Datei oder den gefärbten Ordner.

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

## 18. Tabs der Shells verschieben

Notiert am 2026-12-13: die Tabs der Shells lassen sich verschieben.

## 19. Icons in Menüs

Notiert am 2026-12-13: Menüeinträge zeigen ein Icon, wo es ein eindeutiges gibt (nicht bei jedem Eintrag).
Einträge haben bisher keinen Platz dafür, nur Häkchen und Farbpunkt; einige Befehle der Befehlstabelle haben schon
ein Glyph. Vorschlag: eine Icon-Spalte links vom Text, die sich das Häkchen teilt, gefüllt aus dem Glyph des Befehls.

- **Tab-Menü:** Tab schließen ✕, Geschlossenen Tab wieder öffnen ↺, Tab duplizieren ⧉, Tab anheften (Pin), In neues
  Fenster ↗, Alle Tabs auflisten ☰, Nächster/Vorheriger Tab ←/→.
- **Ansicht-Menü:** die Ansichten mit den Icons, die der Ansicht-Knopf der Befehlsleiste schon zeigt; Versteckte
  Elemente (Auge), Geteilte Ansicht, Vollbild, Aktualisieren ⟳, dazu Vergleichen, Sortieren und Bereiche mit ihrem
  Icon aus der Befehlsleiste.

## 20. Fehler aus der Fehlersuche

Gefunden am 2026-12-13 beim Lesen des Codes (nicht im Programm nachgestellt). „Geprüft“ heißt: im Code
nachvollzogen.

- **Ein geerbtes `$APPIMAGE` lässt das Update ein fremdes Programm ersetzen** (geprüft, Linux-`installation` im
  Platform-Crate): die Variable gilt, sobald sie eine vorhandene Datei nennt, ohne zu prüfen, ob dieser Prozess
  wirklich aus diesem AppImage läuft; Kindprozesse erben sie. Beispiel: ein filemar aus dem Tarball wird aus dem
  Terminal einer anderen AppImage-Anwendung gestartet – filemar bietet sein AppImage-Paket an, „Aktualisieren“
  benennt die fremde Anwendung in `.old` um, legt filemar an ihre Stelle, und das Aufräumen beim nächsten Start
  löscht `.old`: die andere Anwendung ist weg.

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

## 27. Shell-Tab ohne Leisten

Gewünscht am 2026-12-14: ein Shell-Tab zeigt nur die Shell, über die ganze Fläche des Fensters unter der Tab-Leiste;
keine Menü-, Navigations-, Filter-, Befehls-, Vergleichs- und Statusleiste, kein Navigationsbereich, keine
Seitenspalte (Vorschau). Shell-Tabs gibt es schon („Neuer Shell-Tab“, Strg+Umschalt+`, Untermenü mit den gefundenen
Shells wie PowerShell, cmd, bash, zsh, fish); bisher behalten sie alle Leisten außer der Befehlsleiste.

Beschlossen am 2026-12-14:

- **Tab-Leiste bleibt:** sie trägt die Tabs, die Fensterknöpfe und das Verschieben des Fensters (das Fenster hat
  keinen Systemrahmen). Im Vollbild (F11) gilt wie bisher „Tabs im Vollbild zeigen“; Umschalt+F11 („nur der Tab“)
  bleibt, wie es ist.
- **Menüleiste:** in einem Shell-Tab nur, wenn Alt allein oder F10 sie öffnet, auch bei „Menü immer zeigen“.
- **Geteilte Ansicht:** die Leisten verschwinden nur, wenn jede gezeigte Hälfte ein Shell-Tab ist; sonst würden
  Navigationsbereich und Statusleiste beim Wechsel zwischen den Hälften springen.
- **Was wegfällt:** bisher wechselt die Shell eines Shell-Tabs den Ordner, wenn der Nutzer in Adressleiste oder
  Navigationsbereich einen Ordner wählt. Ohne diese Leisten geschieht das nur noch über Befehle, die einen Ordner
  ansteuern (Favoriten, Befehlspalette, „Gehe zu“); Strg+L und die übrigen Bereiche, die nicht zu sehen sind, werden
  beim Wechsel der Tastatur übersprungen.
- **Einstellung:** „Shell-Tabs ohne Leisten“ bei den Shell-Einstellungen, an als Standard; aus heißt: wie bisher.

Phasen:

- **Phase 1, Modell:** gebaut am 2026-12-14. `TabKind` (Ordner, Auftragsansicht, Shells) ist die Art eines Tabs,
  abgeleitet aus seinem Ort und dem Layout seiner Shells; Titel, Icon, Ansicht, Befehlsleiste, Regal, Ablegen von Dateien
  und die Shell-Befehle fragen nur sie. `BarMode` sagt, welche Leisten und Seitenbereiche das Fenster zeigt (bisher: alle, oder
  keine bei Umschalt+F11), und ersetzt `tab_only` in Layout, Fokusfolge, Navigator, Suchfeld, Navigationsbereich und
  Regal. Nebenbei: „Shell in Ordner-Tab verschieben“ wählt nicht mehr die Auftragsansicht als Ordner-Tab.
- **Phase 2, Layout und Tastatur:** gebaut am 2026-12-14. `BarMode` hat die Variante „nur Tab-Leiste“, bestimmt aus
  den Arten der gezeigten Tabs (alle Hälften Shell-Tabs); die Menüleiste folgt der Regel oben. F10 und F11 gehen in
  einer Shell wie bisher an die Shell, dort öffnet also Alt allein die Menüleiste; Alt+Taste bleibt bei der Shell.
  Nebenbei: wer die Menüleiste verlässt, gibt die Tastatur in einem Shell-Tab an die Shell zurück (bisher blieb sie
  nirgends), und mit „Menü immer zeigen“ schluckt ein späteres Esc nicht mehr einmal den Tastendruck.
- **Phase 3, Öffnen ohne Menüleiste:** gebaut am 2026-12-14. Die Shell-Auswahl auch dort, wo man sie ohne
  Menüleiste findet: ein Rechtsklick auf den „+“-Knopf der Tab-Leiste öffnet ein Menü mit „Neuer Tab“ und „Neuer
  Shell-Tab ▸“ mit den gefundenen Shells, dasselbe im Kontextmenü der Tabs unter „Neuer Tab“, und je Shell ein Eintrag
  in der Befehlspalette („Shell › Neuer Shell-Tab › bash“).
- **Phase 4, Einstellung:** gebaut am 2026-12-14. „Shell-Tabs ohne Leisten“ (an) im Abschnitt „Shell-Tabs“ der
  Einstellungsseite „Shell“, mit Texten in `en.po` und `de.po`; aus heißt: Shell-Tabs behalten die Leisten wie
  bisher.

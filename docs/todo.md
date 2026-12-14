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

## 8. Aktive Knöpfe für Sortieren, Gruppieren und Ansicht

- **Icons im Menü:** die Einträge der Ansichten im Menü des Ansicht-Knopfs zeigen ihr Icon nicht.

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

## 10. Ansicht für Fotoordner

Vorgeschlagen am 2026-12-11, noch nicht beschlossen: zu prüfen und auszuarbeiten.

Eine Bilderwand als drittes Mitglied des Untermenüs „Medien", neben Musik und Video: die Bilder im Blocksatz, also
mit erhaltenem Seitenverhältnis und Zeilen, die bündig abschließen, gruppiert nach dem Aufnahmedatum aus den
EXIF-Daten. Ein Klick zeigt das Bild groß, die Pfeiltasten blättern weiter.

Zu klären:

- **Raster:** die Musik- und die Video-Wand haben gleich große Kacheln (`Layout::flush_grid` der Liste); der
  Blocksatz braucht Zeilen aus verschieden breiten Kacheln. Kann das Raster der Liste das lernen, damit Markieren,
  Gummiband, Ziehen und Tastatur weiter der Liste gehören?
- **Seitenverhältnis vor dem Thumbnail:** das Layout braucht die Bildgröße jedes Bilds, bevor es gemalt ist. Woher
  kommt sie schnell (Kopf der Datei, Cache), und wie sieht die Wand aus, bis sie da ist?
- **Aufnahmedatum:** EXIF-Leser in reinem Rust, auf einem Worker, mit Cache; ohne EXIF das Änderungsdatum. Ist das
  eine eigene Gruppierung der Ansicht oder ein neues Kriterium für „Gruppieren nach" in allen Ansichten?
- **Großes Bild:** in der Ansicht selbst (über der Wand) oder im vorhandenen Vorschaubereich; Verhältnis zu
  Doppelklick und Enter, die das Standardprogramm öffnen.
- **Zoom:** die Zeilenhöhe in festen Stufen, wie bei den beiden anderen Wänden mit eigener Stufentabelle.
- **Weitere EXIF-Daten:** Kamera, Brennweite, Ort in der Hover-Zeile; eine Karte der Aufnahmeorte höchstens später.
- **RAW und HEIC:** hängt an den Thumbnailern der Plattform.

## 11. Git-Ansicht

Vorgeschlagen am 2026-12-11, noch nicht beschlossen: zu prüfen und auszuarbeiten. Lohnt sich nur in Repositories.

Der Ordner als Liste mit dem Git-Status je Element (geändert, neu, ignoriert, im Konflikt) und der letzten
Commit-Zeile (Betreff, Autor, Alter).

Zu klären:

- **Ansicht oder Spalten:** vielleicht braucht es keine eigene Ansicht, sondern die Spalten „Git-Status" und „Letzter
  Commit" in der Detailansicht, dazu ein Abzeichen am Icon, das dann in jeder Ansicht erscheint.
- **Quelle:** eine Git-Bibliothek in reinem Rust (`gix`) oder der Aufruf von `git`; in welches Crate das gehört
  (kein UI, kein Plattform-Code) und wie teuer der Status in großen Repositories ist.
- **Letzter Commit je Datei:** kostet einen Gang durch die Historie; nur für die Elemente im Blick, auf einem
  Worker, mit Cache je `HEAD`.
- **Ordner:** der Status eines Ordners als Zusammenfassung seiner Inhalte.
- **Aktualität:** wann neu gelesen wird (Änderung im Ordner, Änderung von `.git/index` und `HEAD`).
- **Außerhalb von Repositories:** die Ansicht ist ausgegraut oder die Spalten bleiben leer.
- **Befehle:** nur anzeigen, oder auch Stagen, Verwerfen und Diff? Vorerst nur anzeigen.

## 12. Programm-Icon

Gemeldet am 2026-12-12: der blaue Rahmen des alten Icons wirkte störend, und in der Taskleiste von Windows fiel das
Ordnerfenster darin nicht genug auf.

Gebaut am 2026-12-14: das neue Icon zeigt den Nachtmahr, einen kleinen lila Alb mit Hörnern, der auf einem goldenen
Ordner hockt und sich mit den Krallen an dessen Kante festhält. Eine helle Umrandung hebt Ohren und Hörner auf dunklem
Grund ab; 16 bis 24 px haben eine eigene, vereinfachte Fassung. Es ist Programm-, Taskleisten- und Tray-Icon, Logo der
README und steht groß auf der Seite „Über filemar". Die Quellen sind zwei SVGs, `make icons` erzeugt daraus PNG und ICO.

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

- **Zwei Prozesse überschreiben einander den Tag-Index** (geprüft): `single_instance` ist am Anfang aus, zwei
  Prozesse sind also üblich. Jeder Prozess schreibt seinen ganzen Tag-Index nach `tags.json` (`tag_index`),
  Getaggtes des anderen fällt aus den Tag-Ansichten, bis seine Ordner wieder gelesen werden. (Die Einstellungen
  führt jeder Prozess vor dem Schreiben mit der Datei zusammen.)
- **Ein selbst überwachter Unterordner verschluckt die Änderung des Elternordners** (geprüft,
  `FolderWatch::changed`): ist der Pfad eines Ereignisses selbst ein überwachter Ordner, wird nur er als geändert
  markiert; wegen des `else if` bekommt der ebenfalls überwachte Elternordner den Eintrag nicht. Beispiel: die
  Liste zeigt `proj`, `proj/src` ist im Navigationsbereich aufgeklappt (oder in einem anderen Tab offen), außerhalb
  von filemar `rm -rf src` – die Liste zeigt `src` weiter; nach `mv src lib` zeigt sie `lib` und das alte `src`.
  Nur Änderungen von außen: filemars eigene Operationen frischen ihre Ordner selbst auf.
- **Ein Ordner, dessen Überwachung fehlschlug, hält bei jedem Ordnerwechsel den Watcher-Thread auf** (nicht
  geprüft; hängt davon ab, ob `watch` auf einem solchen Mount wirklich blockiert): `FolderWatch::sync` schickt bei
  jedem Zeigen die ganze Liste, der Watcher-Thread versucht jeden noch nicht überwachten Ordner erneut, einen nach
  dem anderen, der neueste zuletzt. Liegt ein Hintergrund-Tab oder ein aufgeklappter Ordner auf einer hängenden
  Netzfreigabe, wartet der Thread vor jedem neu geöffneten Ordner deren Zeitüberschreitung ab; Dateien, die in
  dieser Zeit im neuen Ordner entstehen, erscheinen nicht.
- **Ein geerbtes `$APPIMAGE` lässt das Update ein fremdes Programm ersetzen** (geprüft, Linux-`installation` im
  Platform-Crate): die Variable gilt, sobald sie eine vorhandene Datei nennt, ohne zu prüfen, ob dieser Prozess
  wirklich aus diesem AppImage läuft; Kindprozesse erben sie. Beispiel: ein filemar aus dem Tarball wird aus dem
  Terminal einer anderen AppImage-Anwendung gestartet – filemar bietet sein AppImage-Paket an, „Aktualisieren“
  benennt die fremde Anwendung in `.old` um, legt filemar an ihre Stelle, und das Aufräumen beim nächsten Start
  löscht `.old`: die andere Anwendung ist weg.
- **Eine erreichbare Quelle mit falscher Signatur wird stillschweigend übergangen** (geprüft, `update::check`):
  Fehler (Signatur falsch, unsigniert, unbekannter Schlüssel, anderes Ziel) erscheinen nur, wenn keine Quelle
  antwortete. Beispiel: eine Freigabe in der Firma hat eine neuere, falsch signierte Version, GitHub meldet nichts
  Neueres – der Nutzer liest „aktuell“ und erfährt nie, dass das Update der Freigabe abgelehnt wurde.
- **Der Tausch des Programms beim Update ist nicht atomar, Fehler beim Zurückrollen gehen verloren** (geprüft,
  `update::swap`, `update::rollback`): `swap` benennt erst das Programm in `.old` und dann das neue an seine Stelle
  um, dazwischen gibt es kein Programm am Pfad; unter Linux ginge es mit einem einzigen `rename` (vorher ein
  harter Link nach `.old`). Die Aufrufe von `rollback` beim Beenden verwerfen ihr Ergebnis (`let _ =`). Absturz
  oder Stromausfall zwischen den beiden Umbenennungen, oder ein halb gelungenes Zurückrollen, lässt kein filemar
  am Pfad zurück; der Nutzer liest nur „neue Version startete nicht“. Selten.
- **„Alle Reste“ löscht die Update-Dateien anderer laufender filemar-Prozesse** (nicht geprüft, wie weit der Name
  der Instanz reicht): ein Prozess, der den Namen der Instanz als Erster hält, nimmt an, dass sonst keiner läuft
  (`Leftovers::All` in `main`). Unter Windows enthält der Name die RDP-Sitzung, mit `FILEMAR_CONFIG_DIR` einen Hash
  des Ordners, also können andere Prozesse desselben Programms laufen. Beispiel: filemar in zwei RDP-Sitzungen aus
  einer Installation – ein Start in Sitzung 2 löscht `.new-<pid>` und `.download-<pid>` von Sitzung 1, deren Update
  schlägt fehl; löscht er `.old`, während Sitzung 1 auf den Start der neuen Version wartet, gilt das fehlende
  `.old` als Erfolg und Sitzung 1 beendet sich ohne Zurückrollen.
- **Windows: eine als Administrator neu gestartete Instanz führt weitergeleitete Befehlszeilen mit Adminrechten
  aus** (nicht geprüft, vor allem nicht, ob ein Prozess mit mittlerer Integrität die Pipe öffnen darf): nach
  „Als Administrator neu starten“ übernimmt der erhöhte Prozess denselben Pipe-Namen (gleiche SID und Sitzung),
  nimmt weitergeleitete Dateien jedes Prozesses desselben Nutzers an und öffnet sie mit `ShellExecute`. Beispiel:
  ein normaler Prozess startet `filemar.exe C:\Users\x\evil.bat`, die erhöhte Instanz führt die Datei ohne
  UAC-Abfrage als Administrator aus.
- **Ein Ordner in einem Archiv, dessen Name wie ein Archiv endet (`old.zip/`, `site.tar/`), lässt sich nicht
  öffnen** (geprüft, `ArchivePath::split_at` über `ArchiveLocation::nested`): erkannt wird nur am Namen, nicht ob der
  Eintrag eine Datei ist. `resolve_nested` entpackt den ganzen Ordner in den Cache (bei jedem Besuch erneut, weil
  `cache/old.zip` kein File ist) und liefert ihn als Archiv; der Loader findet keine Archivdatei und meldet „nicht
  gefunden“. Kopieren aus dem Ordner scheitert, weil ein Ordner als ZIP geöffnet wird.
- **`file://C:/…` (zwei Schrägstriche, so schreiben es manche Programme) wird ein Netzwerkpfad** (geprüft,
  `address::file_url`): `C:` gilt als Host, unter Windows entsteht `\\C:\Users\…`, unter Unix `//C:/Users/…`.
  Abhilfe: ein Host der Form `<Buchstabe>:` ist der Anfang des Pfads.
- **Windows: ein bloßes Laufwerk wie `C:` in der Adressleiste öffnet einen laufwerksrelativen Pfad statt der
  Wurzel** (im Code nachvollzogen, nicht unter Windows ausprobiert, `address::typed`): `Path::new("C:")` ist nicht
  absolut, wird also `Address::Relative`; `below` hängt den Präfix an, der die Basis ersetzt, heraus kommt
  `Place::Folder("C:")`. Das System liest das als aktuellen Ordner des Prozesses auf C: (etwa den
  Installationsordner), angezeigt als „C:“; „Nach oben“ springt von dort zu „Dieser PC“. In der Befehlspalette
  (ohne gezeigten Ordner) scheitert es mit „braucht einen Ordner“.
- **Linux: Verschieben auf ein anderes Laufwerk entfernt Quellordner ohne Schreibrecht nicht** (geprüft,
  `remove_copied` des lokalen Dateisystems): die kopierten Elemente werden Dateien vor Ordnern entfernt, jedes wird
  erst beim eigenen Entfernen entsperrt, und das Entsperren unter Linux ändert nur Ordner. Die Dateien in einem
  Ordner mit 0o555 scheitern also mit EACCES, bevor ihr Ordner entsperrt ist. Beispiel: einen Baum mit r-x-Ordnern
  (Go-Modul-Cache, von einer CD/ISO kopiert) auf eine andere Platte verschieben – alles ist kopiert, die Quelle
  bleibt ganz, der Nutzer liest „Quelle behalten“, die Kopie am Ziel steht nicht im Undo, und die Ordner der Quelle
  sind danach beschreibbar. Endgültiges Löschen macht es richtig (entsperrt jeden Ordner vor dem Auflisten).
- **Ein abgebrochenes oder gescheitertes Verschieben auf ein anderes Laufwerk lässt eine unbemerkte Kopie am Ziel**
  (geprüft, `copy_tree` im Transfer-Engine): liefert das Kopieren `false` (ein Element scheiterte oder Abbrechen),
  bleibt die Quelle ganz, und die teilweise Kopie kommt weder in `created` noch in `moved`. Beispiel: 10 GB auf
  einen FAT32-Stick verschieben, eine Datei ist über 4 GB – 9,9 GB bleiben auf dem Stick, Undo kennt sie nicht, ein
  zweiter Versuch meldet für jede Datei einen Konflikt. Beim Abbrechen steht nur „Abgebrochen“ da. Beim Kopieren
  dagegen kommt das teilweise kopierte Element ins Undo.
- **Das Entfernen des geleerten Quellordners nach einem Verschieben mit Zusammenführen wird verschluckt**
  (geprüft, `merge` im Transfer-Engine, `_ = src_fs.remove(…)`): wurden alle Kinder verschoben, scheitert aber das
  Entfernen des leeren Ordners (unter Windows in einem anderen Prozess offen, Elternordner nicht beschreibbar),
  bleibt der leere Ordner ohne Meldung stehen.
- **Ein abgebrochener Vorgang kann noch einen Konflikt zeigen, und „Ersetzen“ führt ihn aus** (nicht geprüft, ob
  die Abfrage nach dem Abbrechen noch Konflikte annimmt): `Task::cancel` verwirft nur einen schon angezeigten
  Konflikt. Eine Anfrage, die der Worker geschickt, die Oberfläche aber noch nicht abgeholt hat (Abfrage alle
  200 ms), wird danach noch zum Konflikt. Klickt der Nutzer „Ersetzen“ bei einem Verschieben auf demselben
  Laufwerk, ersetzt `file` das Ziel ohne Blick auf den Abbruch.
- **Der Fortschritt kann über die gezählte Summe laufen** (nicht geprüft, geringe Folgen): eine Quelle der obersten
  Ebene, die beim Verschieben auf demselben Laufwerk mit Ersetzen oder „Beide behalten“ endet, bucht
  `Totals::one(meta)` als erledigt, ruft aber `counts.settle(i)` nicht. Kommt der Zähl-Thread erst danach zu ihr,
  zählt er den schon verschobenen Pfad als null; erledigt ist dann mehr als die Summe, der Balken steht bei 100 %,
  während noch gearbeitet wird.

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

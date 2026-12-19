# Todos filemar

Offene Vorhaben. Die Nummern bleiben fest: Erledigtes wird entfernt, die übrigen Punkte behalten ihre Nummer.

## 2. Ansicht für Videoordner

- **Hardware-Dekodierung:** auf beiden Systemen aus (Linux: ffmpeg in der bwrap-Sandbox der Thumbnailer, die die
  Grafikgeräte nicht durchreicht; Windows: Media Foundation in Software). Entschieden am 2026-12-18: jetzt messen,
  zuerst unter Linux Software gegen Hardware (Zeit je Thumbnail über einen Ordner mit gemischten Videos), danach
  unter Windows. Erst mit den Zahlen wird entschieden, ob sie eingeschaltet wird.

## 3. Ansicht für Audioordner

- **Spektrum:** entschieden am 2026-12-18: es wird gebaut, als zweiter Modus neben der Wellenform, zwischen
  beiden lässt sich umschalten.
- **WMA und Opus:** bestätigt am 2026-12-11: kein zweiter Decoder, solange die Formate beim Benutzen nicht fehlen.
  Fehlen sie, kommt ein zweiter Decoder dazu (unter Windows der Source Reader von Media Foundation im Platform-Crate),
  und der Nutzer wählt den Decoder in den Einstellungen.

## 5. Eigene Befehle als Knöpfe auf einer Benutzerleiste

Die eigenen Befehle (Werkzeuge → eigene Befehle) stehen als Knöpfe auf einer eigenen Leiste des Nutzers, die sich
wie die anderen Leisten zeigen und verbergen lässt.

## 7. Favoriten und Tags am Icon

- **Übrige Spezialansichten:** die Ansichten ohne das Icon der Liste (Landschaft, Metro-Karte, Icicle und andere)
  zeigen den Favoritenstern nicht.

## 9. Spaltenansicht

Später:

- Kontextmenü, Umbenennen und Ziehen aus Eltern- und Vorschauspalten (dort wird bisher nichts markiert).
- Elternspalten in Archiven und auf Servern (jede kostet eine Auflistung; bisher zeigen sie nur die aktive Spalte).

## 14. Kontextmenü aufräumen

- **Später:** in den Einstellungen wählbar, was im Kontextmenü steht und was in „Mehr“ liegt.

## 24. Zufallsauswahl

Eine zufällige Datei aus der Liste, z. B. um aus einem Ordner oder aus Suchergebnissen eine herauszugreifen
(Musik, Bilder, Videos). Entschieden am 2026-12-18:

- Befehl (Menü „Auswahl“ und Befehlspalette): wählt zufällig genau eine Datei aus den gezeigten Elementen, unter
  Beachtung von Filter und Suche, und holt sie ins Bild; erneutes Ausführen würfelt neu.
- Ordner werden nie gezogen. Es gibt keine einstellbare Anzahl und keinen Befehl, der die Datei gleich öffnet.

## 26. Befehlsleiste: Filter platzsparender

Gewünscht am 2026-12-14, entschieden am 2026-12-18: so bauen, damit der offene Filter weniger Breite braucht und
die Gruppen seltener einklappen müssen:

- Das Filterfeld steht rechts, direkt links neben dem Filter-Knopf (bisher: Feld, Chips, Zusammenfassung, Knopf).
- Die Chips Kind, Size, Modified, Type und Tags werden ein Menü, das ein Klick auf das Filtersymbol im Filterfeld
  aufklappt, so wie „Search subfolders“ im Suchfeld.

## 30. Icons beim Start sanft einblenden

Gewünscht am 2026-12-17: Beim Start erscheinen die Icons der Liste eines nach dem anderen, in der Reihenfolge, in der
sie geladen sind; das wirkt wie Ruckeln. Stattdessen sollen sie sanft einblenden, als ein ruhiger Übergang für die
ganze Liste und nicht als Reihe einzelner Sprünge.

- Gebaut am 2026-12-18: Zeigt eine Liste andere Einträge, erscheinen Icons aus dem Cache sofort; die übrigen hält
  sie zurück, bis alle sichtbaren da sind, höchstens 180 ms, und blendet sie dann gemeinsam in 220 ms ein. Was
  später kommt (langsame Thumbnails, Icons nach dem Scrollen), blendet für sich ein, über das, was es ersetzt. Der
  gezeichnete Platzhalter bleibt weg, solange die Liste sammelt. Gilt bei jedem Ordnerwechsel und in allen
  Ansichten, die Icons über die gemeinsame Icon-Zeichnung malen; mit „Reduce motion: On“ und ohne Grafikkarte
  bei „Automatic“ erscheint jedes Icon wie bisher sofort.
- Offen: die Bilder, die Ansichten selbst zeichnen (Cover der Bibliothek, Kacheln der Videoansicht, Gemälde der
  Platformer-Ansicht), und die Icons von Navigationsbereich und Tabs blenden noch nicht ein.

## 31. Offenen Ordner nicht doppelt öffnen

Gewünscht am 2026-12-19: eine neue Einstellung. Ist sie an und soll ein Ordner in einem neuen Tab geöffnet werden,
der schon in einem Tab offen ist, entsteht kein neuer Tab; stattdessen springt filemar zu dem Tab mit diesem Pfad.

- Offen: ob das nur im selben Fenster gilt oder auch Tabs anderer Fenster findet, und ob es auch für Ordner gilt,
  die von außen (Kommandozeile, zweite Instanz) kommen.

## 32. Ansicht für zuletzt bearbeitete Projekte

Gewünscht am 2026-12-19: eine neue Ansicht, deren Fokus auf den Projekten liegt, an denen in den vorherigen Tagen
gearbeitet wurde, nach Thema bzw. Projekt geordnet. Sie braucht eine eigene visuelle Darstellung, die genau das in
den Mittelpunkt stellt.

- **Modell** (entschieden am 2026-12-19): ein Projekt ist ein eigenes, gespeichertes Objekt mit Namen und beliebig
  vielen Karten. Eine Karte ist ein Item: eine Liste von Dateien und Ordnern plus Beschreibung und Tags; sie gehört
  genau einem Projekt. Beim ersten Start ist die Ansicht leer und zeigt einen Assistenten, der Ordner und Dateien
  nach Inhalt, Dateiname, Pfad und/oder Datum vorschlägt; filemar kann Projekte auch selbst anlegen und aktualisieren.
- **Optik** (entschieden am 2026-12-19, nach einer klickbaren Vorschau): kein Tisch. Oben eine schmale Leiste mit der
  Zeitskala (‹ Zeitraum ›, „Heute“, Tag | Woche | Monat, voreingestellt Woche), darunter passen sich die Karten an.
  Jedes Projekt ist eine waagerechte Reihe aufgefächerter, überlappender Karten in leichter, fester 3D-Perspektive
  (keine drehbare Kamera); die Reihen stehen untereinander, die aktive Reihe ist groß, die anderen kompakt. Karten
  im Hochformat einer Pokerkarte (63:88) mit runden Ecken. Vorderseite: Farbbalken des Projekts, Kartenname,
  Vorschau, Beschreibung, Aktivitätsstreifen (Tag: Zeitfenster, Woche: 7 Tage, Monat: ein Feld je Tag), Tags,
  Zahl der Dateien und Ordner. Die Rückseite (umdrehen) zeigt die Dateiliste. ←/→ blättert die Karten, ↑/↓ wechselt
  das Projekt; mit „Reduce motion“ ohne Animation. Jedes Projekt hat eine Farbe und links einen Kopf mit Name und
  Kartenzahl. Markieren gilt je Projekt: markierte stehen oben, ihre Karten leuchten, Filter „Nur markierte“. Projekte
  ohne Aktivität im Zeitraum sind ausgeblendet, markierte bleiben als grauer Stapel. Sortiert wird nach der letzten
  Aktivität, Karten im Projekt ebenso; viele Karten überlappen stärker.
- **Einbindung** (entschieden am 2026-12-19): ein eigener virtueller Ort „Projekte“ (wie Tag oder Jobs) mit einem
  Eintrag im Navigationsbereich; er öffnet sich in einem Tab und zeigt immer alle Projekte, unabhängig vom zuvor
  offenen Ordner. Kein Ansichtsmodus für Ordner.
- **Speicherung** (entschieden am 2026-12-19): zentral in einer Datei `projects.json` im Konfigurationsordner, neben
  Einstellungen und Sitzung; Karten dürfen Dateien von überall enthalten, auch von gerade fehlenden Laufwerken.
- **Schlagwörter der Karte** (entschieden am 2026-12-19): eigene, freie Schlagwörter, beim Projekt gespeichert, nicht
  die filemar-Tags; die Dateien bleiben unberührt, und eine Datei kann in mehreren Karten liegen.
- **Aktivität** (entschieden am 2026-12-19): zählt nach dem Änderungsdatum der Dateien einer Karte, bei Ordnern auch
  dem der Dateien darin (rekursiv, im Hintergrund gelesen); so zählt auch Arbeit in anderen Programmen. Kein eigenes
  Protokoll der Nutzung in filemar.
- **Fehlende Einträge** (entschieden am 2026-12-19): bleiben in der Karte und werden grau mit „fehlt“ gezeigt; der
  Nutzer entfernt sie oder zeigt auf den neuen Ort. Verschiebt oder benennt filemar selbst etwas um, zieht es die
  Karten gleich mit.
- **Suchbereich des Assistenten** (entschieden am 2026-12-19): wählbare Startordner, vorgeschlagen der Benutzerordner,
  ohne Systemordner, Caches und versteckte Ordner; die Startordner stehen danach in den Einstellungen. Ordner aus dem
  filemar-Verlauf (Verlauf, Sitzung, Favoriten) werden bevorzugt vorgeschlagen.
- **Automatik** (entschieden am 2026-12-19): filemar ändert nichts selbst. Neue Projekte, neue Karten und neue Dateien
  für bestehende Karten sammelt es als Vorschläge, die der Nutzer annimmt oder verwirft.
- **Gruppierung des Assistenten** (entschieden am 2026-12-19): nach Ordner und Zeit. Ein Projekt ist ein Ordner mit
  erkennbarer Wurzel (git-Repo, `Cargo.toml`, `package.json` o. ä.) oder ein Ordner direkt unter einem Startordner;
  Karten sind darin die Unterordner bzw. Dateigruppen, die in derselben Arbeitssitzung geändert wurden.
- **Inhalt** (entschieden am 2026-12-19): neben Dateiart und Namen (gleiche Namensstämme wie `Bericht_v1`,
  `Bericht_v2` gehören zusammen) auch Stichwörter aus Textdateien und Dokumenttiteln, um Dateien mit ähnlichem Inhalt
  zusammenzulegen.
- **Karte öffnen** (entschieden am 2026-12-19): Doppelklick oder Enter öffnet die Karte als eigenen virtuellen Ort
  (wie einen Tag) in der normalen Dateiliste, mit allen Ansichten und Befehlen; Zurück führt zu den Projekten.
  Umdrehen ist ein eigener Befehl (z. B. Leertaste).
- **Dateien zuordnen** (entschieden am 2026-12-19): auf drei Wegen. Ziehen aus jeder Liste auf eine Karte (auf den
  Projektkopf: neue Karte); „Zu Karte hinzufügen …“ im Kontextmenü und in der Befehlspalette, mit Auswahl von Projekt
  und Karte (zuletzt benutzte oben) und „Neue Karte“; auf der Rückseite ein Knopf „Hinzufügen …“ mit Dateiauswahl,
  dort lassen sich Einträge auch entfernen.
- **Vorschläge** (entschieden am 2026-12-19): beim Öffnen des Projekte-Orts sucht filemar im Hintergrund, höchstens
  einmal pro Stunde, das Ergebnis wird zwischengespeichert. Vorschläge stehen als blasse Geisterkarten in den Reihen
  bzw. als Geisterreihe, mit Annehmen und Verwerfen.
- **Vorschau der Karte** (entschieden am 2026-12-19): das Thumbnail der zuletzt geänderten Datei mit Vorschaubild,
  ohne eine solche das Icon ihrer Art; der Nutzer kann ein Bild fest wählen, das dann bleibt.
- **Beschreibung der Karte** (entschieden am 2026-12-19): schreibt der Nutzer (Doppelklick auf den Text oder Befehl);
  solange sie leer ist, zeigt die Karte blass eine erzeugte Zeile wie „3 Dateien geändert, zuletzt Bericht_v2.docx“.
- **Von Hand bearbeiten** (entschieden am 2026-12-19): Karte in ein anderes Projekt verschieben (ziehen oder
  „Verschieben nach …“), zwei Projekte zusammenlegen (Karten wandern mit), zwei Karten zusammenlegen (Einträge und
  Schlagwörter vereint), Projektfarbe wählen (zunächst automatisch aus einer Palette). Löschen entfernt nur aus den
  Projekten, nie Dateien. Dazu (vom Nutzer ergänzt): Projekte als erledigt markieren, pausieren und auf Wiedervorlage
  mit Datum setzen.
- **Erledigt und pausiert** (entschieden am 2026-12-19): solche Projekte verschwinden aus den Reihen; ein Umschalter
  in der Zeitleiste („Aktiv | Pausiert | Erledigt | Alle“) zeigt sie. Aktivität in einem pausierten Projekt holt es
  nicht von selbst zurück, sie zeigt nur einen Hinweis am Projektkopf.
- **Wiedervorlage** (entschieden am 2026-12-19): bis zum Datum verhält sich das Projekt wie pausiert. Ab dem Datum ist
  es wieder aktiv und steht ganz oben mit einem Fähnchen „Wiedervorlage“, bis der Nutzer es einmal geöffnet oder das
  Fähnchen weggeklickt hat. Keine Meldung des Systems.
- **In der normalen Liste** (entschieden am 2026-12-19): kein Zeichen an Dateien und Ordnern, die zu einer Karte
  gehören; nur das Kontextmenü zeigt „In Karten: …“ mit Sprüngen zu den Karten.
- Offen: der Bauplan in Phasen (Modell und Speicherung, Ort, Ansicht, Bearbeiten, Assistent und Vorschläge).

## 46. Bug: Platformer-Ansicht, Ziehen der Spielfigur geht nicht

Gemeldet am 2026-12-19. Gewünscht war: Die Spielfigur lässt sich mit der Maus packen, ziehen und an anderer Stelle
loslassen (Schnellreise). Das tut beim Nutzer nichts. (Strg+Mausrad zoomt inzwischen.)

- **Figur ziehen:** Ursache noch nicht gefunden (Suche am 2026-12-19 abgebrochen). Laut Code hebt ein Druck auf die
  Figur sie an, sie hängt am Zeiger und landet beim Loslassen dort; beim Nutzer passiert das nicht.
- Geprüft und in Ordnung: Die Mausereignisse erreichen die Ansicht vor dem Datei-Ziehen der Liste (deren Lauscher
  sitzen am Wurzelelement und kommen in der Bubble-Phase erst nach denen der Ansicht); die Trefferfläche um die Füße
  rechnet mit derselben Kamera und Pixelgröße, mit der die Figur gemalt wird; nichts setzt das Anheben zurück.
- Verdacht 1: Der Tooltip der Ansicht liegt als eigenes Element über der Zeichenfläche. Steht die Figur an der Datei,
  über der der Zeiger ruht, kann sein Feld den Druck abfangen, so dass er die Ansicht nie erreicht.
- Verdacht 2: Ohne gewählte Datei startet GPUI nach 2 Pixeln trotzdem ein leeres Datei-Ziehen (mit Badge und
  Ablage in den gezeigten Ordner beim Loslassen); das stört die Figur laut Code nicht, ist aber unsauber.
- Offen: ob schon das Mausrad ohne Strg zoomen soll (im Level hat es sonst nichts zu tun, außer eine offene Liste zu
  rollen).

## 47. Bug: Platformer-Ansicht, Zoom ruckelt und die Figur bleibt nicht in der Mitte

Gemeldet am 2026-12-19. Der Zoom (Strg+Mausrad) ist schlecht eingebunden: Er ruckelt, ist sehr langsam, und die
Spielfigur bleibt dabei nicht in der Mitte des Bildes.

- Bekannt aus dem Code: Jeder Schritt ändert die Pixelgröße um ein ganzes Vielfaches der Bildschirmpixel, ohne
  Übergang; die Kamera folgt der Figur danach weich nach, statt sie im neuen Maßstab gleich in die Mitte zu nehmen.
  Die Leiste zählt Mausrad-Rasten, so dass kleine Touchpad-Bewegungen erst nach einer ganzen Raste wirken.
- Offen: Ursache für die Langsamkeit (jeder Schritt baut die Zeichenfläche in neuer Größe neu auf).

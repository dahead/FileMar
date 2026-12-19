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

## 33. Platformer-Ansicht: Glocken ein- und ausblenden

Gewünscht am 2026-12-19: eine Taste in der Platformer-Ansicht, die die Glocken über den Dateien aus- und wieder
einblendet.

- Entschieden am 2026-12-19: ausgeblendete Glocken läuten nicht, ein Sprung nach oben ändert dann die Auswahl
  nicht (die Tag-Taste F und Strg+Klick wirken weiter). Beim Öffnen der Ansicht sind die Glocken aus; der Zustand
  wird nicht gespeichert.
- Die Taste ist eine Aktion der Tastenbelegung wie die übrigen, umbelegbar, standardmäßig R (nahe an WASD und frei;
  Tab öffnet schon die Weltkarte, Strg ist nur Umschalttaste und als Belegung nicht möglich).

## 34. Platformer-Ansicht: Weltkarte mit den Pfeiltasten bedienen

Gewünscht am 2026-12-19: Auf der Weltkarte (Tab) wählen die Pfeiltasten einen Ordner aus, und eine Taste reist
dorthin. Bisher geht das nur mit einem Klick.

## 35. Platformer-Ansicht: Tastenhilfe auf Tastendruck

Gewünscht am 2026-12-19: eine Taste, die die Bedienungstasten anzeigt. Bisher stehen sie nur beim Betreten der
Ansicht oben im Bild und verschwinden, sobald sich die Figur einmal bewegt hat.

## 36. Platformer-Ansicht: Enter öffnet die Datei an der Figur

Gewünscht am 2026-12-19: Enter öffnet wie E die Datei, an der die Figur steht. Bisher geht Enter an das Fenster
und öffnet die Auswahl.

## 37. Platformer-Ansicht: Dateien ergonomischer zeigen

Gewünscht am 2026-12-19, die Kritik des Nutzers an der heutigen Darstellung:

- Die Schilder der Gruppen (Buchstaben, Jahre, Dateitypen) sind unschön und schlecht platziert, sie stünden besser
  im Hintergrund.
- Die einzelnen Dateien sind zu schwer zu erreichen und zu markieren, die Laufwege sind zu weit, die Symbole zu groß.
- Videos zeigen im Fernseher kein Thumbnail.
- „Group by“ wird nicht unterstützt; die Schilder folgen nur der Sortierung.
- Der Hintergrund ist zu eintönig.
- Die Namen über den Dateien sind unschön und stören eher.
- Entschieden am 2026-12-19, die Richtung:
  - Gruppen als Zonen statt Schilder: jede Gruppe (Sortiergruppe und „Group by“) ein Abschnitt mit eigenem Boden
    und Hintergrund, ihr Name als großes, ruhiges Banner an der Rückwand (Parallax). Die Signposts in den Lücken
    entfallen; das macht auch den Hintergrund abwechslungsreicher.
  - Dichter und flacher: kleinere Objekte, schmalere Plätze (etwa 2 statt 3 Kacheln); die Dateigröße nicht mehr als
    Sockelhöhe, sondern ruhiger (z. B. ein kleiner Balken am Objekt), damit der Boden eben bleibt. Die frei werdende
    Höhe (heute sind etwa 60 % des Bildes leere Wand) bekommen Häuser und Hintergrund.
  - Namen nur beim Ziel: groß bei der Datei, an der die Figur steht (und unter der Maus), sonst keine Schilder.
  - Schneller zum Ziel: ein Tastenpaar (z. B. Strg+←/→) lässt die Figur zur nächsten/vorigen Datei sausen, und das
    Ziel fasst großzügiger, man muss nicht genau stehen.
  - Auswählen im Laufen: F gehalten markiert alles, woran die Figur vorbeiläuft; eine ausgewählte Datei zeigt das
    am Objekt selbst (Leuchten oder Fahne).
  - Bilder in allen Objekten: der Fernseher zeigt das Thumbnail des Videos, der Lautsprecher das Cover.

## 38. Platformer-Ansicht: Suchen

Gewünscht am 2026-12-19: einen Datei- oder Ordnernamen über die normale Suche eintippen; die Treffer werden
markiert und mit einem Effekt im Level sichtbar gemacht.

- Heute: Das Filterfeld baut das Level nur aus den Treffern neu, und Tippen in der Ansicht springt zwar zum ersten
  passenden Namen, beginnt aber nur mit einer Taste, die keine Aktion hat (Namen mit A, B, D, E, F, G, O, Q, T, W, X
  lassen sich so nicht anspringen), wählt nichts aus und zeigt keinen Effekt.

## 39. Platformer-Ansicht: Zoom und Figur versetzen

Gewünscht am 2026-12-19: Strg+Mausrad und Strg+/- zoomen aus dem Level heraus und wieder hinein. Der Nutzer kann
die Spielfigur mit der Maus packen und an einer anderen Stelle absetzen (Schnellreise). Bisher tut Zoom hier nichts.

## 40. Platformer-Ansicht: Tags an den Objekten

Gewünscht am 2026-12-19: Die Farben der Tags einer Datei oder eines Ordners sind am Objekt bzw. Haus zu sehen.
Bisher zeigt das Level keine Tags.

## 41. Platformer-Ansicht: Drag & Drop vollständig

Gewünscht am 2026-12-19: Dateien, die auf ein Haus gezogen werden, landen in diesem Unterordner (bisher immer im
gezeigten Ordner), und Dateien lassen sich aus dem Level herausziehen, in andere Tabs, Fenster und Programme.

## 42. Platformer-Ansicht: Bereich auswählen

Gewünscht am 2026-12-19: Shift+Klick wählt alle Objekte vom zuletzt gewählten bis zum geklickten aus. Bisher gibt
es nur Strg+Klick für einzelne Objekte.

## 43. Platformer-Ansicht: endgültig löschen

Gewünscht am 2026-12-19: Shift+Entf löscht endgültig, wie in den anderen Ansichten. Bisher wirft die Ansicht
immer in den Papierkorb.

## 44. Platformer-Ansicht: Thumbnails in Suchergebnissen

Gewünscht am 2026-12-19: Auch in Suchergebnissen zeigen die Gemälde (und Fernseher und Lautsprecher, sobald sie Bilder zeigen)
ihre Bilder. Bisher bleiben sie dort leer.

## 45. Platformer-Ansicht: Tooltips unter der Maus

Gewünscht am 2026-12-19: Fährt die Maus über eine Datei oder ein Haus, erscheint der Tooltip wie in den anderen
Ansichten. Bisher zeigt nur die Blase am Ziel der Figur Infos.

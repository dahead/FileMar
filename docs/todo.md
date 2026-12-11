# Todos filemar

Offene Vorhaben. Die Nummern bleiben fest: Erledigtes wird entfernt, die übrigen Punkte behalten ihre Nummer.

## 1. Gruppieren in allen Standardansichten

Umgesetzt am 2026-12-10: „Gruppieren nach" wirkt in jeder klassischen Ansicht. Jede Gruppe beginnt in einer neuen
Zeile (Raster) bzw. in einem eigenen Block aus Spalten (Liste), darüber steht überall derselbe Kopf: Beschriftung
(bei Tags mit Punkt und in der Farbe des Tags), Anzahl klein in Grau, Linie, rechts zwei Icons. Die Pfeiltasten
springen über Gruppengrenzen in dieselbe Spalte bzw. Zeile.
Mockups: https://claude.ai/artifact/8MNHQwUrrC7Mfj1CfzGjY6

Umgesetzt am 2026-12-11:

- **Einklappen:** der Pfeil ganz rechts im Kopf klappt die Gruppe ein und aus. Eine eingeklappte Gruppe zeigt nur
  ihren Kopf mit der Anzahl; ihre Elemente sind nicht mehr in der gezeigten Reihenfolge, also weder markiert noch
  per Maus oder Tastatur erreichbar. Was in ihr markiert war, ist beim Ausklappen wieder markiert. In der Listenansicht behält sie eine leere Spalte für den Kopf. Eingeklappte
  Gruppen gelten, solange der Ordner gezeigt wird und „Gruppieren nach" gleich bleibt.
- **Markierung umkehren:** das Kästchen-Icon kehrt die Markierung der Elemente der Gruppe um (erster Klick markiert
  alle, der zweite hebt sie wieder auf); was außerhalb der Gruppe markiert ist, bleibt.

Offen:

- **Mitlaufender Kopf** (zurückgestellt): eine Angabe der aktuellen Gruppe am oberen Rand, wenn der sichtbare Bereich
  mitten in einer Gruppe beginnt.

## 2. Ansicht für Videoordner

Eine neue Ansicht speziell für Ordner mit Videos, als eigenes Crate `filemar-view-video`.

Aussehen und Bedienung:

- **Raster:** große 16:9-Kacheln ohne Rand und ohne Abstand, das Thumbnail (512 px, aus der vorhandenen
  Thumbnail-Warteschlange) füllt die Kachel beschnitten aus. Die Spaltenzahl folgt der Fensterbreite.
- **Zoom:** die Kachelgröße ist zoombar wie in jeder anderen Ansicht, mit Strg+Mausrad, Strg+Plus und Strg+Minus
  und den Zoom-Befehlen in Menü und Palette, in festen Stufen. Die View besitzt den Zoom selbst
  (`ViewCommands::zoom` und `can_zoom`), an den Enden der Stufen sind die Befehle ausgegraut. Stufen und gewählte
  Größe gehören dieser View allein: sie hat ihre eigene Stufentabelle und merkt sich ihre Größe in ihrem Abschnitt
  der Einstellungen, der Zoom einer anderen Ansicht ändert sie nicht.
- **Kein Text im Ruhezustand:** beim Überfahren erscheint unten ein dunkler Verlauf mit Name, Dauer und Auflösung
  (vorhanden; Dauer und Auflösung kommen, sobald die Maus 150 ms auf der Kachel ist).
- **Vorschau beim Überfahren** (vorhanden): ist die Maus 150 ms auf einer Kachel, entsteht ein Storyboard aus zehn
  Standbildern, gleichmäßig über die Länge verteilt. Die Mausposition in der Kachel wählt das Bild (links der
  Anfang, rechts das Ende), eine dünne Linie am unteren Rand zeigt die Stelle. Die Standbilder sind Keyframes: ein
  kurzes Video mit nur einem Keyframe zeigt zehnmal dasselbe Bild.
- **Abspielen** (vorhanden; seit 2026-12-11 ohne Play-Knopf beim Überfahren): ein einfacher Klick auf die Kachel eines Videos markiert sie wie in jeder Ansicht und spielt das Video
  in der Kachel ab, ohne Ton. Strg- und Umschalt-Klick markieren nur, Ziehen startet nichts. Einen runden Knopf hat
  nur die Kachel des Videos im Spieler: beim Überfahren des laufenden Videos das Pause-Zeichen, in der pausierten
  Kachel das Play-Zeichen, auch ohne Maus. Nur der Knopf pausiert; der Druck auf ihn gehört ihm allein, er
  markiert, öffnet und zieht nichts. Ein Klick auf den Knopf oder daneben auf die pausierte Kachel setzt fort. Das
  Thumbnail bleibt stehen, bis das erste Bild da ist, dann wird in 200 ms übergeblendet. Esc stoppt, ein Klick auf
  die Fortschrittslinie (die unteren 14 Punkte der Kachel) springt an die Stelle. Es läuft immer nur ein Video;
  scrollt die Kachel aus dem Bild oder wechselt der Ordner, endet es, ebenso am Ende des Videos (die Kachel zeigt
  wieder ihr Thumbnail), beim Start eines anderen Videos und beim Doppelklick. Beim Wechsel auf einen anderen Tab
  pausiert es (`ListChange::Hidden`) und geht erst auf einen Klick weiter. Die Kachel des laufenden Videos zeigt
  statt der Standbilder ihr Video und ist nur mit dem Rahmen markiert, nicht getönt. Die Kachel eines pausierten
  Videos hat die Vorschau wieder: neben dem Knopf wählt die Maus das Standbild, unter dem Knopf und ohne Maus steht
  das angehaltene Bild; ein Klick auf die Fortschrittslinie springt an die Stelle des Standbilds.
- **Doppelklick und Enter** öffnen den Standardplayer, Strg und Umschalt markieren wie in jeder Ansicht.
- **Ordner und andere Dateien:** schlichte dunkle Kacheln mit Icon und Name.
- **Server und Archive:** nur Thumbnails, weder Vorschau noch Abspielen.

Technik:

- **Elemente:** die View scannt nichts selbst; Elemente, Reihenfolge und Markierung kommen aus dem `ListCore`.
- **Gemeinsames Kachelteil** (vorhanden, `filemar_view::media_tiles`): die Kacheln sind das Raster der Liste
  selbst, ohne Rand und Abstand (`Layout::flush_grid`), darum gehören Markieren, Gummiband, Ziehen, Tastatur und
  Scrollen den Zeilen der Liste und sind nicht nachgebaut. Das Teil enthält das Raster aus Breite, Kachelbreite und
  Form, die Schrittlogik des Zooms (aus einer Stufentabelle die nächste größere oder kleinere Stufe), die Marken
  für Markierung und Fokus, die Hover-Zeile, die Fortschrittslinie, den runden Knopf zum Abspielen und Pausieren
  und das Bild aus BGRA-Pixeln. Geteilt ist nur
  der Code, kein Wert. Das View-Crate enthält Storyboard, Bildstrom und die Stufentabelle der 16:9-Kacheln.
- **Domänentypen** (vorhanden, im Platform-Crate, von `filemar-view` weitergereicht): `FrameSize` (Zielgröße in Pixeln),
  `VideoFacts` (Dauer, Bildgröße), `VideoFrame` (BGRA-Pixel und Stelle im Video, das Format von `RenderImage`),
  `Storyboard` (die Standbilder als ein Bild mit Zellen nebeneinander), `VideoError` (`NoDecoder`, `Unsupported`,
  `Io`; `NoDecoder` führt zu einem einmaligen Hinweis), dazu `VideoPosition` (Stelle im Video), `StillCount`
  (Zahl der Standbilder) und `VideoDecoder` (eine Variante je Decoder).
- **Bereich `Videos` im `Platform`-Trait** (vorhanden, blockierend, nur auf Workern): `decoders`, `facts`,
  `storyboard` und `play`, jeder Aufruf nennt den Decoder; `play` gibt einen `VideoStream` zurück, dessen
  `next_frame` das nächste Bild liefert und dessen Drop den Decoder beendet. Die View erreicht den Bereich über den
  Port `ViewHost::videos()`.
- **Linux:** `ffprobe` für die Fakten (vorhanden); ein `ffmpeg`-Prozess, der die Datei zehnmal mit je einem Sprung
  auf einen Keyframe öffnet und die Bilder zu einem Streifen zusammensetzt, für das Storyboard (vorhanden; je
  Eingang `-threads 1 -skip_frame nokey`, gemessen an 2,2 GB in 4K/HEVC: 1,1 s statt 7 s bei 55 s CPU-Zeit); ein
  `ffmpeg`-Prozess, der rohe BGRA-Bilder in Kachelgröße mit 30 Bildern pro Sekunde in eine
  Pipe schreibt, für das Abspielen (vorhanden; ein Bild darf höchstens 15 s auf sich warten lassen). Alle laufen in
  der bwrap-Sandbox der Thumbnailer, mit Zeitlimit. Hardware-Dekodierung
  zunächst aus (die Sandbox reicht die Grafikgeräte nicht durch; zu messen). Ohne ffmpeg zeigt die Ansicht nur
  Thumbnails.
- **Windows** (vorhanden, unter Linux nur gelintet): der Source Reader von Media Foundation für Fakten, Storyboard
  und Abspielen, skaliert und nach BGRA gewandelt von dessen Video-Prozessor. ffmpeg ist dort nicht nötig. Fehlt
  Windows der Codec (HEVC, AV1 je nach Rechner), bleibt es beim Thumbnail. Media Foundation wird beim ersten Aufruf
  geladen und nicht gelinkt: ein Windows ohne Medienfunktionen (N-Editionen) startet filemar trotzdem und bietet
  keinen Decoder an. Das Storyboard nimmt je Standbild das erste Bild nach dem Sprung auf den Keyframe; beim
  Abspielen fallen die Bilder zwischen Keyframe und gewünschter Stelle weg und von schnelleren Dateien alles über
  30 Bilder pro Sekunde. Dekodiert wird in Software, ohne Zeitlimit (die Aufrufe des Readers kehren erst zurück,
  wenn die Datei geantwortet hat).
- **Storyboard-Cache** (vorhanden, für beide Systeme derselbe Code): als PNG im Cache-Ordner des Systems
  (`filemar/storyboards`, die neuesten 300 Dateien), Schlüssel aus Pfad, Änderungszeit, Größe und Format der Standbilder; im Speicher die letzten zwölf, je
  Standbild ein `RenderImage` (ein Streifen von 3840 Pixeln Breite bekäme im Sprite-Atlas eine eigene, viermal so
  große Textur).
- **Abspielen** (vorhanden): ein Thread holt die Bilder, wartet bis zur Zeit des Bilds und legt es in einen Platz
  für genau ein Bild; das Malen macht daraus ein `RenderImage` und gibt das alte mit `drop_image` frei. Pause heißt,
  der Thread liest nicht weiter, die volle Pipe hält den Decoder an. Springen startet den Strom an der neuen Stelle
  neu; ein pausiertes Video zeigt dann das Bild dort und bleibt pausiert. Die Bilder sind so groß, dass sie die
  Kachel in Gerätepixeln bedecken, höchstens so groß wie das Video. Ein Bild, das mehr als 100 ms zu spät kommt,
  setzt die Uhr neu (ein zu langsamer Decoder spielt langsamer statt immer weiter hinterher); nimmt 30 Bilder lang
  kein Malen ein Bild ab (die Liste ist verdeckt), wartet der Thread. GPUI-Bilder haben keine eigene Deckkraft: die
  Überblendung steht als Alpha in den Pixeln der ersten Bilder.
- **Einstellungen:** die View hat einen eigenen Abschnitt der View-Einstellungen und eigene Zeilen auf der Seite
  „Spezialansichten" (`SettingsSpec` in ihrer Registrierung): Vorschau beim Überfahren an oder aus, Abspielen bei
  Klick an oder aus, und der Decoder als Auswahl. Der Decoder ist ein Enum mit einer Variante je Decoder, den das
  System anbietet; die Auswahl zeigt nur, was der Bereich `Videos` als vorhanden meldet. Die Kachelgröße dieser View
  steht im selben Abschnitt; geändert wird sie durch den Zoom. Vorhanden sind die Kachelgröße, der Schalter der
  Vorschau und die Auswahl des Decoders („Automatisch" und was ein Worker der View als vorhanden gemeldet hat; die
  Einstellungsseite hat keinen eigenen Worker zum Fragen) und der Schalter für das Abspielen.

Offen:

- **Hardware-Dekodierung:** auf beiden Systemen aus; zu messen, ob sie sich lohnt.

## 3. Ansicht für Audioordner

Umgesetzt am 2026-12-11 als Crate `filemar-view-audio` (Modus „Musik", mit der Video-Ansicht im Untermenü
„Medien" des Ansicht-Menüs).

Aussehen und Bedienung:

- **Raster:** quadratische Kacheln ohne Rand und ohne Abstand, jede zeigt das Cover. Die Spaltenzahl folgt der
  Fensterbreite.
- **Zoom:** die Kachelgröße ist zoombar wie in jeder anderen Ansicht, mit Strg+Mausrad, Strg+Plus und Strg+Minus
  und den Zoom-Befehlen in Menü und Palette, in festen Stufen (96 bis 480 Punkte). Die View besitzt den Zoom selbst
  (`ViewCommands::zoom` und `can_zoom`), an den Enden der Stufen sind die Befehle ausgegraut. Stufen und gewählte
  Größe gehören dieser View allein: sie hat ihre eigene Stufentabelle und merkt sich ihre Größe in ihrem Abschnitt
  der Einstellungen, der Zoom einer anderen Ansicht ändert sie nicht.
- **Cover:** das in die Datei eingebettete Bild aus den Tags, sonst `cover.jpg` oder `folder.jpg` im Ordner des
  Stücks (Groß- und Kleinschreibung egal, `cover.jpg` zuerst), sonst eine erzeugte Kachel mit Titel und Interpret
  auf einer Farbe aus dem Albumnamen. Sind die Thumbnails in den allgemeinen Einstellungen aus, sind alle Kacheln
  erzeugte.
- **Kein Text im Ruhezustand:** beim Überfahren erscheint ein dunkler Verlauf mit Titel (ohne Tag: der Dateiname),
  Interpret und Dauer, über dem Band der Wellenform.
- **Wellenform:** die Fortschrittslinie der Kachel ist die Wellenform der Datei als Balken in einem Band am
  unteren Rand, einmal auf einem Worker berechnet und im Cache abgelegt. Sie erscheint in der Kachel des Stücks im
  Spieler (hell bis zur erreichten Stelle) und in der Kachel, auf der die Maus 150 ms ruht. Ein Klick in sie
  springt an die Stelle. Bis sie berechnet ist, zeigt die spielende Kachel die schlichte Fortschrittslinie.
- **Abspielen** (seit 2026-12-11 ohne Play-Knopf beim Überfahren): ein einfacher Klick auf die Kachel eines Stücks
  markiert sie wie in jeder Ansicht und spielt die Datei von vorn ab. Strg- und Umschalt-Klick markieren nur,
  Ziehen startet nichts. Einen runden Knopf hat nur die Kachel des Stücks im Spieler, auch ohne Maus: das
  Pause-Zeichen, solange es spielt, das Play-Zeichen, solange es pausiert ist. Nur der Knopf pausiert; der Druck
  auf ihn gehört ihm allein, er markiert, öffnet und zieht nichts. Ein Klick auf den Knopf oder daneben auf die
  pausierte Kachel setzt fort. Esc stoppt. Beim bloßen Überfahren ertönt nichts. Die Kachel im Spieler ist nur
  mit dem Rahmen markiert, nicht getönt.
- **Lautstärke:** das bloße Mausrad über dem runden Knopf des Stücks im Spieler ändert die Lautstärke, je Raste
  um 10 % (10 bis 100 %), und merkt sie in den Einstellungen der View. Überall sonst auf der Kachel scrollt das
  Rad die Liste, Strg+Mausrad zoomt auch über dem Knopf. Einen Regler in der Kachel gibt es nicht.
- **Doppelklick und Enter** öffnen immer das Standardprogramm. Der Doppelklick nimmt zurück, was sein erster
  Klick am Spieler getan hat: ein damit gestartetes Stück endet, ein damit fortgesetztes pausiert wieder; ein
  anderes spielendes Stück pausiert. Strg und Umschalt markieren wie in jeder Ansicht.
- **Ende und Pause des Stücks:** es endet an seinem Ende, bei Esc, beim Verlassen des Ordners oder der Ansicht und
  beim Schließen des Tabs. Beim Wechsel auf einen anderen Tab pausiert es (`ListChange::Hidden`, das die App
  einer Liste meldet, deren Tab nicht mehr zu sehen ist) und geht erst auf einen Klick auf den Knopf weiter. Beim
  Scrollen läuft es weiter.
- **Ordner und andere Dateien:** schlichte dunkle Kacheln mit Icon und Name.
- **Server und Archive:** schlichte Kacheln, weder Cover noch Abspielen.

Technik:

- **Elemente:** die View scannt nichts selbst; Elemente, Reihenfolge und Markierung kommen aus dem `ListCore`.
- **Gemeinsames Kachelteil:** Raster, die Schrittlogik des Zooms (aus einer Stufentabelle die nächste größere oder
  kleinere Stufe), Hover-Zeile, Fortschrittslinie, der runde Knopf, die schlichte Kachel, das Bild, das seine Kachel füllt, und der
  Ort des Umbenennen-Felds kommen aus `filemar_view::media_tiles`, das auch die Video-Ansicht nutzt. Geteilt ist
  nur der Code, kein Wert. Das View-Crate enthält Cover, Wellenform, die Anzeige des Spielers und die
  Stufentabelle der quadratischen Kacheln.
- **Decoder und Ausgabe in Rust:** `rodio` 0.23 bindet `symphonia` (dekodiert MP3, FLAC, Ogg Vorbis, AAC, WAV) und
  `cpal` (gibt aus: unter Windows über WASAPI, unter Linux über ALSA) zusammen und rechnet die Abtastrate der Datei
  auf die des Geräts um. Eine Umsetzung für Linux und Windows ohne `#[cfg]` in filemar, ffmpeg ist nicht nötig.
- **Crate `filemar-audio`** (ohne UI, ohne Plattform-Code): der Spieler (ein eigener Thread hält Gerät und
  Decoder; das Gerät wird beim Start eines Stücks geöffnet und an dessen Ende zurückgegeben), der Tag-Leser
  und die Wellenform mit ihrem Cache (`filemar/waveforms` im Cache-Ordner des Systems, die neuesten 5000
  Dateien, je 516 Byte). Die App hängt den Spieler als Dienst ein (`ViewHost::audio()`).
- **Gerätewechsel:** meldet der Strom einen Fehler (Kopfhörer ein- oder ausgesteckt), öffnet der Spieler das neue
  Standardgerät (bis zu zehn Versuche im Abstand von 300 ms) und spielt an der Stelle weiter.
- **Springen:** der Spieler öffnet die Datei an der neuen Stelle neu, statt den laufenden Strom zu bitten; so
  wartet sein Thread nie auf ein Gerät, das gerade verschwunden ist.
- **WMA und Opus:** erst wenn die Formate wirklich fehlen (ihre Kacheln zeigen Tags und Cover, das Abspielen meldet
  „Format nicht unterstützt"). Dann kommt ein zweiter Decoder dazu, unter Windows der Source Reader von Media
  Foundation im Platform-Crate, und der Nutzer wählt den Decoder in den Einstellungen.
- **Eigener Port `Audio`:** `play`, `pause`, `resume`, `seek`, `stop`, `set_volume`, der Zustand (`state`: nichts,
  oder ein Stück mit Phase, Länge und Stelle) und ein fehlgeschlagenes Stück (`take_failure`). Jeder Aufruf kehrt
  sofort zurück und ändert den Zustand gleich, der Thread des Spielers zieht nach. Der Ton läuft von selbst zum
  Gerät, die View fragt nur Stelle und Zustand ab (alle 100 ms, solange die spielende Kachel zu sehen ist); es
  gibt kein gemeinsames Stream-Trait mit den Videos.
- **Ein Spieler für das ganze Programm:** der Spieler ist ein Dienst der App, die View steuert ihn und zeigt ihn an.
  Musik läuft beim Scrollen weiter, und zwei Fenster spielen nie gleichzeitig: ein Stück, das ein Fenster
  startet, löst das des anderen ab, und jede Audio-Ansicht zeigt die Kachel des Stücks im Spieler.
- **Tags:** `lofty` (reines Rust, auf beiden Systemen gleich) liest Titel, Interpret, Album, Dauer und das
  eingebettete Bild. Ein Worker liest die Stücke im Blick in Stapeln von höchstens 48; ein Bild, das mehrere
  Stücke tragen (ein Album), wird einmal dekodiert und als ein Bild gehalten (320 Pixel, höchstens 300 über die
  gerade gezeigten hinaus).
- **Einstellungen:** die View hat einen eigenen Abschnitt der View-Einstellungen und eine eigene Zeile auf der
  Seite „Spezialansichten" (`SettingsSpec` in ihrer Registrierung): die Lautstärke als Auswahl in Schritten von
  10 %. Eine Auswahl des Decoders erscheint erst, wenn es mehr als einen gibt. Die Kachelgröße dieser View steht
  im selben Abschnitt; geändert wird sie durch den Zoom.

Offen:

- **Spektrum:** vorerst keines (entschieden am 2026-12-11). Es kommt höchstens später als zweiter Modus neben der
  Wellenform in Frage; darüber wird entschieden, wenn der Autor die Wellenform im laufenden Programm gesehen hat.
- **WMA und Opus:** bestätigt am 2026-12-11: kein zweiter Decoder, solange die Formate beim Benutzen nicht fehlen.

## 5. Befehlsleiste aus Gruppen

Gewünscht am 2026-12-11. Die Befehlsleiste soll nicht mehr fest im Code stehen, sondern aus Gruppen bestehen, die
sich zeigen, verbergen und später auch bearbeiten lassen. Vorbild sind die anpassbaren Leisten von Toolbar97 und
Windows 2000/XP. filemar soll dabei schlank bleiben: gebaut wird zuerst nur Stufe 1, über alles Weitere wird danach
entschieden.

Begriffe:

- **Befehlsleiste:** die eine Zeile unter der Adresszeile.
- **Gruppe:** eine benannte, geordnete Folge von Knöpfen. Zwischen zwei gezeigten Gruppen steht ein Trenner.

Die Standardgruppen in ihrer Reihenfolge; zusammen ergeben sie genau die heutige Leiste:

| Gruppe | Inhalt |
|---|---|
| Neu | Neu▾ |
| Bearbeiten | Ausschneiden, Kopieren, Einfügen, Umbenennen, Löschen |
| Anordnen | Sortieren▾, Gruppieren▾, Ansicht▾ |
| Zoom | Verkleinern, Zurücksetzen, Vergrößern |
| Eigene Befehle | die eigenen Befehle mit „Als Knopf zeigen" |
| Filter | das Filterfeld mit seinen Chips, nur als Ganzes |
| Ordner | Ordneransicht speichern, Favorit, Versteckte Elemente |
| Bereiche | Navigationsbereich, Vorschau, Befehlsleiste |
| Shell | Shell, Shell▾ |
| Programm | Ablage, Einstellungen |

Der Filter nimmt den freien Platz der Zeile: was vor ihm steht, ist linksbündig und wird im schmalen Fenster
abgeschnitten, was hinter ihm steht, ist rechtsbündig. Ist der Filter verborgen, bleibt an seiner Stelle die Lücke.
Eine eigene Ausrichtung je Gruppe gibt es darum nicht.

### Stufe 1: Leiste aus Daten

Umgesetzt am 2026-12-11 in den Phasen 5.1 bis 5.3. Das Programm sieht aus wie zuvor; neu ist nur, dass sich jede
Gruppe einzeln zeigen und verbergen lässt.

Domänenmodell:

- **`ToolbarGroup`** (vorhanden seit 2026-12-11, Phase 5.2; Enum im Core, eine Variante je Standardgruppe): kennt die
  Reihenfolge (`ALL`) und ihren Titel als Message-Id (`title`). Sie steht mit ihrem serde-Namen in der
  Einstellungsdatei, nirgends sonst als Text.
- **`ToolbarLayout`** (vorhanden seit 2026-12-11, Phase 5.3; Record im Core, Feld `layout.toolbar` der
  Einstellungen): die verborgenen Gruppen. Beantwortet `visibility(group)` und ändert mit `set_visibility`; die
  Leiste läuft selbst über alle Gruppen, weil auch der Platz der verborgenen Filter-Gruppe zählt. Unbekannte Gruppen
  einer anderen Version werden beim Lesen übergangen. Eine Reihenfolge speichert es noch nicht: ohne Editor kann sie
  niemand ändern.
- **`ToolbarContent`** (vorhanden; Enum in der App, da es Befehle nennt): was eine Gruppe zeigt.
  `Items(&[ToolbarItem])` für feste Knöpfe, `CustomCommands` für die eigenen Befehle aus den Einstellungen, `Filter`
  für das Filterfeld. `ToolbarGroup` → `ToolbarContent` ist eine erschöpfende Zuordnung an einer Stelle.
- **`ToolbarItem`** (vorhanden; Enum in der App), eine Variante je Art von Knopf:
  - `Run(ToolbarCommand)`: führt einen Befehl der Registry aus. `ToolbarCommand` nennt den Befehl (`Cmd`), die
    Element-Id und, wo der Knopf anders heißt als der Befehl, den Text des Tooltips. Glyph, „aktiv" und „angehakt"
    kommen vom Befehl selbst.
  - `Menu(ToolButton)`: ein Knopf mit Menü (Neu, Sortieren, Gruppieren, Ansicht, Shell▾), wie bisher mit Mausrad und
    Strg+Klick. `ToolButton` nennt Icon, Beschriftung und Tooltip selbst.
  - `FolderView`, `Shell`, `Shelf`: die drei Knöpfe mit eigenem Verhalten (Ordneransicht speichern oder vergessen,
    Shell zeigen ohne Rücksicht auf den Tastaturfokus, die Ablage mit ihrem Flyout).
- **Zeichnen** (vorhanden): die Leiste läuft über die Gruppen und zeichnet deren Inhalt; vor jeder gezeigten Gruppe
  außer der ersten steht ein Trenner, der Filter trennt die linke von der rechten Seite.
- **Glyph am Befehl** (vorhanden seit 2026-12-11, Phase 5.1): der Eintrag eines Befehls in der Befehlstabelle nennt
  sein Glyph (`Command::glyph`), die Leiste liest es von dort. Ein Befehl ohne Glyph erscheint als Knopf mit seinem
  Text.
- **`Cmd::ToolbarGroup(ToolbarGroup)`** (vorhanden seit 2026-12-11, Phase 5.3): ein Befehl je Gruppe, der sie zeigt
  oder verbirgt und sein Häkchen aus dem `ToolbarLayout` liest; in der Einstellungsdatei heißt er
  `ToolbarGroup(<gruppe>)`. Die zehn Befehle stehen im Menü Ansicht, in der Palette und sind mit Tastenkürzel
  belegbar. Er ersetzt `Cmd::ZoomBar`; `layout.show_zoom_bar` und die Zeile „Zoom-Knöpfe" der Einstellungen sind
  entfallen, eine zuvor verborgene Zoom-Gruppe ist wieder zu sehen. Eine Gruppe ohne Knöpfe (keine eigenen Befehle)
  zeigt auch keinen Trenner.

Entschieden am 2026-12-11: die zehn Häkchen stehen in einem eigenen Untermenü „Ansicht → Befehlsleiste", nicht
direkt im Menü Ansicht. Der Schalter „Befehlsleiste" unter „Ansicht → Bereiche", der die ganze Zeile zeigt und
verbirgt, bleibt, wo er ist.

Entschieden am 2026-12-11 zur verborgenen Filter-Gruppe:

- Sie verhält sich wie die verborgene Befehlsleiste: der Befehl „Filter" (Strg+F) geht ins Suchfeld der Adresszeile
  mit dem Bereich „Dieser Ordner", und die Chips mit der Zusammenfassung erscheinen als eigene Zeile unter der
  Adresszeile, über der Befehlsleiste.
- Welche Gruppen rechtsbündig stehen, bestimmt die Position der Filter-Gruppe in der Reihenfolge, nicht ob sie
  gezeigt wird; so bleibt die Lücke.
- Die erste Gruppe nach der Lücke bekommt keinen Trenner: die Lücke trennt schon.

### Spätere Stufen

Noch nicht beschlossen; entschieden wird, wenn Stufe 1 benutzt ist.

- **Stufe 2, Editor:** eine Seite „Befehlsleiste" in den Einstellungen. Gruppen anlegen, umbenennen, löschen und
  umsortieren; je Gruppe Befehl hinzufügen (jeder Befehl der Registry, auch Menüeinträge wie „Absteigend"),
  entfernen, verschieben, Trenner innerhalb der Gruppe und vor ihr, Beschriftung je Knopf (`ToolbarCaption`: nur Icon
  oder Icon mit Text; bis dahin zeigt jeder Befehlsknopf nur sein Icon), „Zurücksetzen" auf den Standard. Die Standardgruppen werden direkt geändert, nicht kopiert. Die Einstellungsdatei nennt Befehle dann
  mit ihrer `CommandId`, die beim Laden einmal in `Cmd` gewandelt wird. „Anpassen …" im Menü öffnet die Seite.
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

Umgesetzt am 2026-12-11.

- **Favoriten:** ein Element, das Favorit ist, trägt einen kleinen goldenen Stern an der oberen linken Ecke seines
  Icons bzw. Thumbnails. Der Stern gehört zum Icon selbst, darum erscheint er in jeder Ansicht, die das Icon der
  Liste malt: in den Standardansichten, in der Zeitleiste und auf den schlichten Kacheln der Musik- und der
  Video-Ansicht. Auf den Kacheln mit Bild (Cover, Video-Thumbnail) sitzt er in der oberen linken Ecke der Kachel.
- **Tags:** in der Musik- und der Video-Ansicht stehen die Farbpunkte der Tags in der oberen rechten Ecke der
  Kachel. In den Symbolansichten sitzen sie wie zuvor an der oberen rechten Ecke des Icons.
- **Technik:** die Liste hält die Favoriten mit ihrem Namen (`FavoriteMarks`, einmal je Änderung der Einstellungen
  genommen) und beantwortet `ListFacts::is_favorite`; der Pfad eines Elements wird nur gebildet, wenn ein Favorit
  seinen Namen trägt. Ein Ordner ist Favorit über den Ort, als der er sich öffnet, eine Datei über ihren Pfad.

Offen:

- **Tags in Liste, Details und Kacheln:** dort bleiben die Punkte neben dem Namen, weil sie das kleine Icon der Zeile
  verdecken würden. Zu entscheiden, ob sie trotzdem ans Icon sollen.
- **Übrige Spezialansichten:** die Ansichten ohne das Icon der Liste (Landschaft, Metro-Karte, Icicle und andere)
  zeigen Favoriten nicht.

## 8. Aktive Knöpfe für Sortieren, Gruppieren und Ansicht

Umgesetzt am 2026-12-11.

- **Sortieren und Gruppieren:** solange ihre Wahl gilt, stehen Icon und Beschriftung des Knopfs in der Akzentfarbe,
  die Beschriftung fett; ohne getönten Hintergrund, der den an-/aus-Knöpfen vorbehalten bleibt. „Gruppieren nach"
  gilt, sobald gruppiert wird, „Sortieren", sobald die Liste anders sortiert ist als die Sortierung der
  Einstellungen (Name aufsteigend, solange der Nutzer dort nichts anderes gewählt hat).
- **Ansicht:** der Knopf zeigt das Icon der aktiven Ansicht und heißt weiter „Ansicht"; ohne Liste zeigt er das
  allgemeine Icon. Alle 18 Ansichten haben ein eigenes Linien-Icon.
- **Technik:** jede Ansicht bringt das Icon ihrer Modi selbst mit (`ModeIcon` an `ModeSpec`), gezeichnet mit dem
  `Pen`, der dafür in die UI-Basis gezogen ist.

Offen:

- **Icons im Menü:** die Einträge der Ansichten im Menü des Knopfs zeigen ihr Icon nicht.

## 9. Spaltenansicht

Vorgeschlagen am 2026-12-11, Plan vom selben Tag, die vier offenen Fragen am selben Tag entschieden.
Klickbares Mockup (Mausklicks und Pfeiltasten gehen): https://claude.ai/artifact/T2GtgDofS3zj9tyHpNcjAV

Miller Columns als neue Navigationsansicht: jede Ordnerebene ist eine Spalte, rechts daneben steht der Inhalt des
Ordners unter dem Cursor. Man sieht den Pfad und die Nachbarordner gleichzeitig und kommt mit den Pfeiltasten
schnell durch tiefe Bäume.

Aussehen und Bedienung (Vorschlag):

- **Drei Arten von Spalten**, von links nach rechts:
  - *Elternspalten:* je Ordner auf dem Weg zum gezeigten Ordner eine Spalte mit dessen Inhalt. Der Ordner, durch den
    der Weg führt, ist grau hinterlegt.
  - *Aktive Spalte:* der Ordner des Tabs. Sie ist die Liste selbst: Markierung, Cursor, Umbenennen, Gummiband,
    Ziehen und Ablegen, Icons, Tags, ausgeschnittene Elemente, Filter und Tippen zum Suchen arbeiten wie in der
    Detailansicht. Die Markierung hat die Akzentfarbe, der Grund ist eine Spur heller.
  - *Vorschauspalte:* steht der Cursor auf genau einem Ordner, zeigt die Spalte rechts dessen Inhalt in gedämpfter
    Schrift, nach 150 ms Ruhe. Der Tab bleibt dabei, wo er ist: kein Eintrag im Verlauf.
- **Zeilen:** wie in der Detailansicht mit nur der Spalte „Name": Icon, Name, bei Ordnern rechts ein Pfeil. Kein
  Spaltenkopf.
- **Anfang der Kette:** der Ort der Seitenleiste (Persönlicher Ordner, Laufwerk, Favorit), unter dem der Ordner
  liegt, und zwar der tiefste; sonst die Wurzel des Dateisystems.
- **Klick:** in einer Elternspalte geht der Tab in den Ordner dieser Spalte und markiert das angeklickte Element; in
  der Vorschauspalte geht er in den Ordner unter dem Cursor und markiert das angeklickte Element. Ein Doppelklick
  auf eine Datei öffnet sie, in jeder Spalte. Ob dafür der einfache Klick reicht (Standard) oder erst der
  Doppelklick den Ordner wechselt, ist in den Einstellungen wählbar; mit „Doppelklick" tut der einfache Klick in
  einer Seitenspalte nichts.
- **Tasten:** Links geht in den Elternordner und markiert den Ordner, aus dem man kommt. Rechts geht in den Ordner
  unter dem Cursor und setzt den Cursor auf dessen erstes Element. Alle anderen Tasten gehören der Liste.
- **Scrollen:** jede Spalte scrollt für sich senkrecht (Mausrad über ihr). Der Streifen der Spalten scrollt
  waagerecht (Umschalt+Mausrad, waagerechtes Rad) und rückt nach jedem Ordnerwechsel so, dass die aktive Spalte und
  die Vorschauspalte zu sehen sind.
- **Breite:** alle Spalten sind gleich breit (Standard 220 Punkte; entschieden am 2026-12-11, eigene Breiten je
  Spalte kommen später). Ziehen an einem Trenner ändert die Breite aller
  Spalten; sie steht im Abschnitt der View in den Einstellungen.
- **Zoom:** wie in der Detailansicht über die Icongröße; Zeilenhöhe und Icons aller Spalten folgen.
- **Sortierung, versteckte Elemente, Ordner zuerst:** gelten in allen Spalten wie in der Liste. Der Filter und
  „Gruppieren nach" wirken nur in der aktiven Spalte.
- **Vorschau einer Datei:** der vorhandene Vorschaubereich des Fensters (Alt+P), der dem Element unter dem Cursor
  folgt (entschieden am 2026-12-11). Die Ansicht malt keine eigene Vorschau; die rechte Spalte des Mockups steht
  für diesen Bereich.
- **Blättern:** die Ansicht bleibt beim Wechsel des Ordners stehen, auch wenn der neue Ordner eine gespeicherte
  Ansicht hat (`stays_on_browse`).
- **Archive, Server, „Dieser PC", Papierkorb, Tags, Suchergebnisse:** nur die aktive Spalte, ohne Eltern- und
  Vorschauspalten.
- **Menü:** der Modus „Spalten" steht im Ansicht-Menü direkt bei den Standardansichten, mit eigenem Icon (drei
  senkrechte Spalten).

Domänenmodell (Crate `filemar-view-columns`, das UI-freie im Modul `model`):

- **`ColumnChain`:** die Ordner vom Anfang der Kette bis zum Elternordner des gezeigten Ordners, je Glied
  (`ChainLink`) der Ordner (`LocalPath`) und der Name des Kindes, durch das der Weg führt. Entsteht aus dem Ort des
  Tabs und den Orten der Seitenleiste; `None` für einen Ort, der kein lokaler Ordner ist.
- **`ColumnRole`** (Enum): `Ancestor` (mit dem Namen des Kindes auf dem Weg), `Current`, `Peek`. Die Rolle bestimmt
  Hintergrund, Hervorhebung und was ein Klick tut, an einer Stelle mit erschöpfendem `match`.
- **`SideListing`:** der gelesene Inhalt einer Eltern- oder Vorschauspalte: die Elemente (`Listing`) und ihre
  gezeigte Reihenfolge, sortiert und gefiltert nach versteckt wie die Liste.
- **`SideState`** (Enum): `Loading`, `Ready(SideListing)`, `Failed(ReadFailure)`; `ReadFailure` nennt den Grund
  (kein Zugriff, nicht gefunden, anderes) für die Zeile, die statt der Elemente erscheint.
- **`SideColumn`:** eine Spalte, die die View selbst liest: Ordner, Rolle, `SideState`, senkrechte Scrollposition.
- **`ListingRules`:** wonach ein `SideListing` gebaut wird (Sortierung, Platz der Ordner, versteckte Elemente),
  einmal aus der Liste genommen; ändert es sich, werden die Spalten neu sortiert.
- **`ColumnWidth`:** die Breite einer Spalte in Punkten, mit Grenzen (160 bis 480) und Standard.
- **`Strip`:** die Geometrie des Streifens: aus Breite der Ansicht, `ColumnWidth` und Zahl der Spalten die Rechtecke
  der Spalten und Trenner und die waagerechte Scrollposition; beantwortet, was unter einem Punkt liegt
  (`StripHit`: `Row { column, row }`, `Divider`, `Column`, `Outside`).
- **`ColumnId`:** welche Spalte gemeint ist (Position im Streifen), statt einer nackten Zahl.
- **`ReadRequest` / `ColumnRead`:** was ein Worker liest (Ordner, `ListingRules`, Leser des Systems) und was er
  meldet (Ordner und `SideListing` oder `ReadFailure`), mit dem Lauf (`OfRun`), damit Ergebnisse eines verlassenen
  Ordners verfallen.
- **`ListingCache`:** die zuletzt gelesenen `SideListing` nach Ordner (höchstens 24), damit Links und Rechts ohne
  Flackern gehen.
- **`SideClick`** (Enum): womit eine Seitenspalte den Ordner wechselt, `Single` (Standard) oder `Double`.
- **`ColumnsSection`:** der Abschnitt der View in den Einstellungen: die `ColumnWidth` und der `SideClick`.

Technik:

- **Aktive Spalte:** dasselbe Muster wie die Abfahrtstafel der Metro-Ansicht: die Zeilen der Liste
  (`filemar_view::rows`, Layout der Details) in einem Teilrechteck der Ansicht, Maus dort über `PressTo::Rows` und
  `RowsMove` an die Liste gereicht. In Phase 9.1 zu prüfen: Zeilen ohne Spaltenkopf (das Layout der Details lässt
  oben Platz für ihn).
- **Seitenspalten:** die View liest sie auf einem Worker über `ViewHost::dir_reader()`, baut das `Listing` und
  sortiert mit den Funktionen der Liste (`sort_indices`, `shown_order`). Gemalt werden sie mit den Teilen aus
  `filemar_view::paint` (Icon aus dem Icon-Cache des Hosts, Name), ohne die Zeilen-Komponente, denn die gehört der
  Liste des Tabs.
- **Navigieren:** über `ListRequest::Navigate { place, reselect }`; die View wechselt den Ordner nie selbst.
- **Aktualität:** die aktive Spalte folgt dem Watcher der Liste. Die Seitenspalten werden neu gelesen bei
  `ListChange::FoldersChanged` für ihre Ordner, beim Auffrischen (F5) und wenn sich die `ListingRules` ändern. Einen
  eigenen Watcher haben sie nicht: was ein anderes Programm in einem Elternordner ändert, erscheint erst nach F5.
- **Texte:** neue Message-Ids (`view.columns`, der leere Ordner, die Lesefehler) in `en.po` und `de.po`.

Phasen (je Phase ein Commit, nach `cargo clippy` und `cargo fmt`):

- **9.1 Crate und aktive Spalte:** Crate `filemar-view-columns` mit `ViewSpec`, Modus, Icon und Texten, eingetragen
  in die Liste der Views. Die Ansicht zeigt nur die aktive Spalte in Standardbreite als Zeilen der Liste, links im
  Fenster. Ergebnis: eine benutzbare, schmale Ansicht mit allem, was die Liste kann.
- **9.2 Elternspalten:** `ColumnChain`, `SideListing`, `SideState`, `ListingRules`, der Worker und der `Strip`.
  Die Elternspalten werden gelesen und gemalt, der Streifen steht am rechten Ende. Noch ohne Maus.
- **9.3 Maus und Tasten:** Klick und Doppelklick in Elternspalten, Links und Rechts, Mausrad je Spalte und
  waagerechtes Scrollen des Streifens, Hover; `SideClick` mit `ColumnsSection` und seiner Auswahl auf der Seite
  „Spezialansichten".
- **9.4 Vorschauspalte:** `ColumnRole::Peek` mit der Wartezeit, Klick in ihr, `ListingCache`.
- **9.5 Breite:** `ColumnWidth` in der `ColumnsSection`, Ziehen am Trenner, Zeile auf der Einstellungsseite, sanftes
  Nachrücken des Streifens (150 ms).
- **9.6 Aktualität und Fehler:** Neulesen bei `FoldersChanged`, F5 und geänderten Regeln; die Zeile für leere und
  nicht lesbare Ordner.
- **9.7 Ablegen in Seitenspalten:** ein gezogenes Element landet im Ordner unter dem Zeiger oder im Ordner der
  Spalte (`ViewDrop::drag_over`).

Entschieden am 2026-12-11:

- **Einfacher Klick navigiert**, wie im Finder, und ergibt einen Eintrag im Verlauf; in den Einstellungen auf
  Doppelklick umstellbar.
- **Vorschau der Datei:** der vorhandene Vorschaubereich des Fensters, keine eigene Spalte.
- **Anfang der Kette:** der tiefste Ort der Seitenleiste, unter dem der Ordner liegt.
- **Eine Breite für alle Spalten.**

Einschränkungen dieses Plans:

- **Kein Watcher für Eltern- und Vorschauspalten:** was ein anderes Programm in einem Elternordner ändert, erscheint
  dort erst nach F5. Änderungen durch filemar selbst (Dateioperationen, Tags, ein anderes Fenster) erscheinen
  sofort, und die aktive Spalte folgt wie jede Liste ihrem Watcher.
- **Seitenspalten nur für lokale Ordner:** Archive, Server und die übrigen Orte zeigen nur die aktive Spalte.
- **Keine Markierung in Seitenspalten:** darum dort weder Kontextmenü noch Umbenennen noch Ziehen.

Offen:

- **Vorschaubereich beim Betreten:** ob der Wechsel in die Spaltenansicht den Vorschaubereich von sich aus zeigt,
  wenn er gerade verborgen ist (und beim Verlassen wieder verbirgt), oder ob er bleibt, wie der Nutzer ihn mit
  Alt+P gestellt hat.

Später, nicht in diesem Plan:

- **Eigene Breite je Spalte** (gewünscht am 2026-12-11): jeder Trenner ändert nur seine Spalte; zu klären, ob die
  Breite nach Ebene oder nach Ordner gemerkt wird.
- Kontextmenü, Umbenennen und Ziehen aus Eltern- und Vorschauspalten.
- Elternspalten in Archiven und auf Servern (jede kostet eine Auflistung).
- Watcher für die Seitenspalten.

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

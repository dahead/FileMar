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
- **Musik, Videos und Spalten** (gewünscht am 2026-12-14): „Gruppieren nach" soll in allen Standardansichten wirken,
  also in allen außer denen unter „Daten" und „Erkunden". Heute wirkt es nur in den klassischen Ansichten (Details,
  Liste, Kacheln, mittelgroße und große Symbole); in Musik, Videos und Spalten sind die Einträge gesperrt.
  - **Domänenmodell:** heute entscheidet die Abfrage, ob der Modus klassisch ist (in `Grouping::wants` und bei der
    Freigabe der Befehle). Stattdessen sagt jede Ansicht in ihrem `ViewSpec` selbst, ob sie Gruppen zeigt (ein Enum
    mit den Varianten „zeigt Gruppen" und „übergeht sie"); Liste und Befehle fragen nur das. Die Ansichten unter
    „Daten" und „Erkunden" übergehen Gruppen.
  - **Musik und Videos:** beide nutzen das Raster der Liste (`Layout::flush_grid`), das Gruppen schon kann, bisher
    aber leere bekommt. Sie geben die Gruppenanfänge weiter und malen denselben Kopf wie die klassischen Ansichten,
    als Zeile zwischen den randlosen Kacheln; Pfeiltasten über Gruppengrenzen und Einklappen kommen vom Raster.
  - **Spalten** (entschieden am 2026-12-14): jede Spalte gruppiert ihre eigenen Elemente. Die aktive Spalte nutzt
    das Details-Layout der Liste, das Gruppen schon kann, bisher aber leere bekommt. Die Eltern- und die
    Vorschauspalten malt die Ansicht selbst; sie brauchen die Gruppen ihres Ordners und denselben Kopf. Entschieden
    am 2026-12-14: ihr Kopf hat nur den Pfeil zum Einklappen, „Markierung umkehren" fehlt, weil dort nichts markiert
    wird.
  - Phasen, je ein Commit: (1) das Merkmal am `ViewSpec` statt der Abfrage auf klassische Modi, ohne sichtbare
    Änderung; (2) Musik und Videos zeigen Gruppen; (3) die aktive Spalte der Spaltenansicht; (4) die Eltern- und
    Vorschauspalten.
  - Phasen 1 und 2 gebaut am 2026-12-14, vom Nutzer noch nicht ausprobiert: `GroupUse` (`Shows`, `Passes`) am
    `ViewSpec`; die Ansichten lesen die Gruppen der Liste über `RowFacts::groups`. In Musik und Videos beginnt jede
    Gruppe eine neue Zeile randloser Kacheln unter ihrem Kopf, Einklappen und „Markierung umkehren" gehen wie in den
    klassischen Ansichten.
  - Phasen 3 und 4 gebaut am 2026-12-14, vom Nutzer noch nicht ausprobiert. Die aktive Spalte gruppiert wie die
    Detailansicht. Die Eltern- und Vorschauspalten gruppieren ihren Ordner selbst (`SideGrouping`, beim Lesen auf
    dem Worker) und liegen dafür im selben Details-Layout wie die aktive Spalte; eingeklappte Gruppen gelten je
    Spalte, solange sie ihren Ordner zeigt. Nach Tags und Duplikaten gruppieren sie nicht, weil sie keine Tags
    lesen: dann bleiben sie ungruppiert. Nach Typ bildet dort jede Endung eine eigene Gruppe, auch wenn zwei
    Endungen denselben Typnamen haben (die Liste fasst sie über die Typnamen der Icons zusammen).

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
- **Bilder** (vorhanden seit 2026-12-12): ist „Thumbnails anzeigen" eingeschaltet, füllt das Thumbnail des Bildes
  die Kachel beschnitten aus wie bei einem Video; beim Überfahren steht der Name im dunklen Verlauf. Vorschau und
  Abspielen gibt es dort nicht. Ohne Thumbnails ist es eine schlichte Kachel.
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

Die Phasen 9.1 bis 9.7 sind am 2026-12-11 gebaut (Crate `filemar-view-columns`, Modus „Spalten" bei den
Standardansichten). Klickbares Mockup, nach dem sie aussieht: https://claude.ai/artifact/T2GtgDofS3zj9tyHpNcjAV

Anders gebaut als geplant:

- **Zoom:** eigene Icongröße der Ansicht (die Stufen der Detailansicht), im Abschnitt der View im Look des Tabs,
  statt der Icongröße der Standardansichten: die gilt nur für deren Modi.
- **Gruppieren nach** wirkt in der Spaltenansicht nicht, auch nicht in der aktiven Spalte: die Liste gruppiert
  nur die Standardansichten.
- **Platz für die Vorschauspalte:** der Streifen hält rechts der aktiven Spalte immer eine Spaltenbreite frei,
  damit er nicht springt, wenn die Vorschauspalte kommt und geht.
- **Doppelklick in einer Seitenspalte:** der zweite Klick gilt dem Element des ersten, auch wenn die Spalten
  inzwischen gerückt sind: eine Datei wird geöffnet, in einen Ordner geht der Tab hinein.

Einschränkungen:

- **Seitenspalten nur für lokale Ordner:** Archive, Server und die übrigen Orte zeigen nur die aktive Spalte.
- **Keine Markierung in Seitenspalten:** darum dort weder Kontextmenü noch Umbenennen noch Ziehen.
- **Seitenspalten ohne Tags, Favoritenstern und Icons der Benutzerordner:** sie zeigen das Icon des Typs, das
  eigene Icon der Datei oder den gefärbten Ordner.

Offen:

- **Vorschaubereich beim Betreten:** ob der Wechsel in die Spaltenansicht den Vorschaubereich von sich aus zeigt,
  wenn er gerade verborgen ist (und beim Verlassen wieder verbirgt), oder ob er bleibt, wie der Nutzer ihn mit
  Alt+P gestellt hat.
- **Eigene Breite eines einzelnen Ordners zurücknehmen:** die Breite, die ein Ordner durch Ziehen am Trenner oder
  den Doppelklick darauf bekommen hat (gemerkt je Ordner, die letzten 200), geht für einen einzelnen Ordner nur
  weg, indem man die Spalte genau auf die Standardbreite zieht. Für alle Ordner zugleich: Einstellungen, „Daten
  löschen", „Spaltenbreiten".
- **Leere Mitte bei einer Datei** (gemeldet und entschieden am 2026-12-12): steht der Cursor auf einer Datei,
  bleibt der Platz der Vorschauspalte leer. Der Platz entfällt dann: der Streifen hält nur noch Platz frei, wenn
  eine Vorschauspalte da ist, und der Rest (die Spalten, der Vorschaubereich) nutzt die Breite. Dass der Streifen
  dadurch rückt, wenn der Cursor zwischen Ordnern und Dateien wechselt, ist in Kauf genommen.

Später:

- Kontextmenü, Umbenennen und Ziehen aus Eltern- und Vorschauspalten.
- Elternspalten in Archiven und auf Servern (jede kostet eine Auflistung).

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

Gemeldet am 2026-12-12, noch nicht bearbeitet:

Betrifft das Icon überall, wo es erscheint (Programm, Taskleiste, README).

- **Blauer Rahmen:** der blaue Rahmen des Icons wirkt etwas störend.
- **Ordnerfenster zu unauffällig:** in der Taskleiste von Windows fällt das Ordnerfenster im Icon nicht genug auf.

## 13. Tab-Runde durch alle Bereiche

Gewünscht am 2026-12-12. Tab und Shift+Tab (wie F6) gehen heute durch Adressleiste, Suchfeld, Navigationsbereich,
Dateiliste, zweite Hälfte und Shell. Es fehlen:

- **Vorschaubereich:** er nimmt die Tastatur an; die Pfeiltasten, Bild auf/ab, Pos1 und Ende blättern in der
  Vorschau.
- **Befehlsleiste** (wenn eingeblendet): sie nimmt die Tastatur an; die Pfeiltasten gehen von Knopf zu Knopf, Enter
  und Leertaste lösen ihn aus, Pfeil ab öffnet sein Menü.

Gebaut am 2026-12-14, vom Nutzer noch nicht ausprobiert. Die Runde geht jetzt: Adressleiste → Suchfeld/Filter →
Befehlsleiste → Navigationsbereich → Dateiliste → zweite Hälfte → Vorschaubereich → Shell.

- **Vorschaubereich:** zeigt einen Rahmen in der Akzentfarbe, solange er die Tastatur hat. Ein Text blättert (Pfeile
  zeilenweise, links/rechts nur bei Text ohne Umbruch), ein gezoomtes Bild verschiebt sich; ein Klick in die
  Vorschau nimmt der Liste die Tastatur nicht. Befehle auf die gewählten Elemente (Entf, F2, Enter …) tun dort
  nichts, Esc gibt die Tastatur an die Liste zurück, ebenso das Ausblenden mit Alt+P.
- **Befehlsleiste:** ein Ring markiert den Knopf; links/rechts überspringen gesperrte Knöpfe und laufen am Ende
  herum, Pos1/Ende springen zum ersten/letzten. Ein per Tastatur geöffnetes Menü markiert seinen ersten Eintrag und
  gibt die Tastatur beim Schließen an die Leiste zurück. Esc gibt sie an die Liste. Das Filterfeld bleibt eine eigene
  Station der Runde, kein Knopf der Leiste.

## 14. Kontextmenü aufräumen

Die beiden Varianten „Klassisch“ und „Modern“ (Einstellungen → Darstellung → Kontextmenü) funktionieren, bestätigt am
2026-12-14. Offen:

- **Später:** in den Einstellungen wählbar, was im Menü steht und was in „Mehr“ liegt.

## 16. Thumbnails im Voraus erzeugen

Gebaut am 2026-12-12, vom Nutzer am 2026-12-14 ausprobiert: der Befehl „Miniaturansichten im Voraus erstellen" im
Menü Ansicht und als Knopf der Befehlsleiste (Gruppe des Ordners, neben den versteckten Elementen) schaltet die Einstellung `thumbnails_ahead` um (am Anfang aus). Ist sie an und zeigt die Liste
Thumbnails, entstehen nach denen im Bild auch die aller übrigen gezeigten Dateien, in der Reihenfolge der Liste und
in der Größe, in der die Ansicht sie zeigt. Sie kommen nur in den Thumbnail-Cache des Systems. Zwei der drei
Thumbnail-Threads arbeiten voraus, einer bleibt immer für das Sichtbare frei. Verlässt die Liste den Ordner, verfällt
der Rest. Ein Bild, für das das System keinen Thumbnailer hat, dekodiert filemar unter Linux selbst und legt das
Thumbnail seitdem ebenfalls im Cache des Systems ab. Offen:

- **Start erst mit der ersten Datei im Bild:** die Größe erfährt der Cache aus den Anfragen der Ansicht. Stehen
  oben nur Ordner, beginnt das Vorauserzeugen erst, wenn die erste Datei ins Bild kommt.
- **Neue Dateien:** kommt in einem gezeigten Ordner später eine Datei dazu, entsteht ihr Thumbnail erst, wenn sie
  im Bild ist.
- **Thumbnails wirken nachgeladen** (gemeldet am 2026-12-14): das Vorauserzeugen funktioniert, aber in manchen
  Ordnern sind die Vorschaubilder nicht sofort da, sondern erscheinen wie nachgeladen. Unklar, ob das Lesen der schon
  erzeugten Thumbnails aus dem Cache so lange dauert oder ob doch nicht alle erzeugt wurden; der Nutzer testet noch
  einmal und meldet sich.

## 17. Mehrfach-Umbenennen überarbeiten

Der Dialog „n Elemente umbenennen“ (F2 mit mehreren markierten Elementen) wird neu gebaut. Bisher: ein festes,
kleines Fenster, die Vorschau ohne Scrollleiste und ohne vollen Pfad, keine Hervorhebung, Schalter als Text, nur
ein Suchen/Ersetzen, keine Presets. Entschieden am 2026-12-13:

- **Rezept statt Optionen:** eine geordnete Liste von Ersetzungsregeln, jede mit eigenem Suchtext, Ersatz, Regex,
  Groß-/Kleinschreibung, „alle Treffer“ und Bereich (Name, Endung, beides) und einzeln ein- und ausschaltbar;
  dazu Namensmuster (`{name}`, `{n}`, `{date}`, `{today}`), Zähler und Schreibweise mit eigenem Bereich. Die
  Regeln wirken der Reihe nach.
- **Hervorhebung als Diff** zwischen altem und neuem Namen: was wegfällt oder sich ändert, im alten Namen gelb
  hinterlegt, was dazukommt, im neuen Namen grün. Rot bleibt Fehlern vorbehalten. Berechnet nur für die sichtbaren
  Zeilen.
- **Fenster:** größer, an einem Griff unten rechts in der Größe veränderbar, ein Maximieren-Knopf neben dem X
  macht den Dialog so groß wie das filemar-Fenster (noch einmal: zurück). Die Vorschau füllt den Rest, hat eine
  Scrollleiste und zeigt den vollen Pfad als Tooltip. Größe und letzte Einstellungen gelten nur, solange das
  Fenster offen ist; dauerhaft gespeichert werden nur Presets.
- **Icons mit Tooltip statt Text** für die Schalter der Regeln, den Bereich, die Schreibweise und den Zähler.
- **Presets:** mitgelieferte stehen im Code (aus denselben Typen, der Compiler prüft sie), eigene liegen als je
  eine TOML-Datei in `<config>/presets/rename/`, der Dateiname ist der Name. Laden, „Speichern unter …“
  (Überschreiben nach Rückfrage), Löschen, Importieren (mehrere Dateien, geprüft, dann in den Ordner kopiert),
  Exportieren, „Ordner öffnen“. Mitgelieferte lassen sich nicht löschen; die Einstellung „Mitgelieferte Presets
  zeigen“ blendet sie aus. Der Ordner wird bei jedem Öffnen des Dialogs neu gelesen.

Gebaut am 2026-12-13 (alle vier Phasen), vom Nutzer noch nicht ausprobiert. Die Presets stehen oben rechts im
Dialog in einem Menü; „Ordner öffnen“ schließt den Dialog und zeigt den Ordner in der Liste. Ein importiertes
Preset, dessen Name schon vergeben ist, kommt als „Name (2)“ dazu. Die Einstellung steht unter Dateien →
„Mehrere Elemente umbenennen“ und als Häkchen im Preset-Menü.

Phasen, je ein Commit:

1. Rezept mit Regelliste, Schreibweise mit Bereich und Diff der Namen im Modell (`filemar_fs::rename`); der Dialog
   bedient vorerst die erste Regel.
2. Fenster: Größe, Griff, Maximieren, Vorschau mit Scrollleiste, Tooltip mit vollem Pfad, Hervorhebung.
3. Regelliste mit +/−, Häkchen und Reihenfolge; Icons für die Schalter, den Bereich, die Schreibweise und den
   Zähler.
4. Presets: mitgelieferte, eigene Dateien, Laden, Speichern, Löschen, Import, Export, Ordner öffnen, Einstellung.

Nachtrag, entschieden am 2026-12-13: die Vorschau wird eine echte Tabelle.

- **Spalten:** Häkchen, Alter Name, Neuer Name, Status (der Grund, warum ein Name nicht geht, steht dort statt hinter
  dem Namen). Die Ränder zwischen den Spalten lassen sich ziehen; die Status-Spalte füllt den Rest. Die Breiten
  bleiben wie die Fenstergröße erhalten, solange filemar läuft.
- **Abwählen:** ein Häkchen je Zeile nimmt das Element vom Umbenennen aus, das Häkchen im Kopf wählt alle an oder
  ab (Strich, wenn nur manche gewählt sind). Ein abgewähltes Element behält seinen Namen, der damit belegt bleibt;
  der Zähler zählt nur gewählte Elemente.
- **Von Hand:** F2 oder Doppelklick auf den neuen Namen öffnet ein Feld in der Zeile (Name ohne Endung markiert,
  F2 wechselt den markierten Teil), Enter übernimmt, Esc bricht ab. Ein Name von Hand bleibt, auch wenn sich das
  Rezept ändert, wird wie jeder Name geprüft und ist gekennzeichnet; ↺ in der Zeile gibt ihn ans Rezept zurück.
- **Auswahl:** ein Klick wählt eine Zeile, ↑/↓/Pos1/Ende wandern, Leertaste schaltet ihr Häkchen.

5. Modell: je Element gewählt/abgewählt und Name aus dem Rezept oder von Hand (`filemar_fs::rename`); Zähler und
   Kollisionen beachten beides.
6. Tabelle: Spalten mit ziehbaren Rändern, Häkchen je Zeile und im Kopf, Status-Spalte, Zeilenauswahl mit Tastatur.
7. Name von Hand: Feld in der Zeile mit F2/Doppelklick, Kennzeichen und ↺.

Phasen 5–7 gebaut am 2026-12-13, vom Nutzer noch nicht ausprobiert. Ein Name von Hand steht kursiv mit „Von Hand“
im Status; Enter auf dem unveränderten Namen aus den Regeln lässt das Element bei den Regeln.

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
  führt seit 2026-12-13 jeder Prozess vor dem Schreiben mit der Datei zusammen.)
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

## 21. Gespeicherte Suchen: Fortschritt nicht in der Filterleiste

Beim Öffnen einer gespeicherten Suche steht ihr Stand („461 Ergebnisse in 9,6 s · 1 Ordner konnte nicht gelesen
werden“) in der Filterleiste zwischen den Filter-Knöpfen (Art, Größe, Änderungsdatum, Typ, Tag) und „Suche
bearbeiten“. Solange die Suche läuft, ändert sich der Text laufend, und die Knöpfe rechts davon rutschen hin und her
(gesehen bei einer Suche über viele Dateien, die einige Sekunden dauerte).

- Der Stand der Suche kommt aus der Filterleiste heraus; die Leiste behält eine feste Anordnung.
- Stattdessen zeigt die Statusleiste unten Fortschritt und Ergebnis (Anzahl, Dauer, nicht lesbare Ordner).
- Die Suche läuft als normaler Job: sie erscheint bei den laufenden Vorgängen mit Fortschritt und lässt sich dort
  abbrechen wie andere Jobs.

Gebaut am 2026-12-14, vom Nutzer noch nicht ausprobiert:

- **Filterleiste:** neben den Chips steht während einer Suche nur noch „Suche speichern“ bzw. „Suche bearbeiten“;
  Stand, Ladebalken und „Stopp“ sind dort weg. Ohne Suche zeigt sie wie bisher „12 von 340 Elementen“ beim Filtern.
- **Statusleiste:** ein eigener Teil hinter der Anzahl der Elemente: „Suche läuft … 120 Ergebnisse · src/foo“, danach
  „461 Ergebnisse in 9,6 s · 1 Ordner konnte nicht gelesen werden“. Er wird zuerst abgeschnitten, wenn der Platz fehlt.
- **Job:** jede Suche (Namen, Inhalt, gespeicherte Suche) läuft als Job „Suche nach „…““ in der eigenen Spur der
  Scans: sie wartet auf keinen Job und hält keinen auf. Karte und Jobs-Ansicht zeigen „n Ergebnisse“ und den Ordner,
  in dem sie gerade sucht, mit Pause und Abbrechen; die Zeile der Jobs in der Statusleiste nennt sie ohne Prozent.
  Abbrechen behält die gefundenen Treffer. Endet die Suche, verschwindet ihr Job sofort, ohne fertige Karte und ohne
  Eintrag bei den erledigten Jobs: das Ergebnis steht in der Statusleiste, und bei jeder Pause im Tippen beginnt eine
  neue Suche. Die Karte erscheint wie bei jedem Job erst nach 1,5 s.

## 23. Suchfeld oben rechts: mehrere Muster mit `;`

Das Suchfeld am rechten Ende der Navigationsleiste nimmt nur ein Muster. „Nach Muster auswählen“ und gespeicherte
Suchen nehmen dagegen schon mehrere, durch `;` getrennt (`*.jpg; *.png`): ein Element passt, wenn eines davon
passt (`NamePatterns`).

- Das Suchfeld nimmt dieselbe Schreibweise, beim Filtern im Ordner wie beim Suchen in Unterordnern.
- Jedes Teilmuster folgt den bisherigen Regeln (Platzhalter passen auf den ganzen Namen, einfacher Text auf einen
  Teil davon); leere Teile zählen nicht.
- Offen: ob die Inhaltssuche `;` ebenso als „oder“ liest oder als Zeichen im gesuchten Text. Bis das entschieden
  ist, sucht sie den Text mit `;` wie getippt.

Gebaut am 2026-12-14, vom Nutzer noch nicht ausprobiert: Filter (Suchfeld und Filterfeld der Befehlsleiste), Suche
nach Namen in Unterordnern, die Treffermarken der Ansichten (z. B. FSN) und die Unterordner, die die Landschaft beim
Filtern behält, lesen den Text alle als Muster mit `;` (`NamePatterns`).

## 24. Zufallsauswahl

Eine zufällige Auswahl aus der Liste, z. B. um aus einem Ordner oder aus Suchergebnissen ein paar Dateien
herauszugreifen (Musik, Bilder, Videos).

- Befehl (Menü „Auswahl“ und Befehlspalette): wählt zufällig ein Element oder eine einstellbare Anzahl aus den
  gezeigten Elementen, unter Beachtung von Filter und Suche; erneutes Ausführen würfelt neu.
- Offen: ob Ordner mitzählen oder nur Dateien, und ob es auch „ein zufälliges Element öffnen“ geben soll.

## 25. Eigene Farben für Tags

Für eigene Tags gibt es nur die neun Farben der Palette (`PaletteColor`: Rot, Orange, Gelb, Grün, Türkis, Blau,
Lila, Rosa, Grau). Gespeichert wird die Farbe eines Tags schon als beliebiger RGB-Wert (`TagDef::color`), nur die
Oberfläche bietet nicht mehr an.

- Neben den Paletten-Feldern steht ein Feld „Eigene Farbe…“. Es öffnet einen Farbauswahl-Dialog und zeigt danach
  die gewählte Farbe.
- Der Dialog ist ein allgemeines Widget, so dass ihn später auch die Ordnerfarben nutzen können (sie haben dieselbe
  Palette und denselben RGB-Wert).

Entschieden am 2026-12-14: der Dialog entsteht in maynard als eigenes Crate `gpui_color_dialog` (hängt nur von
`gpui` ab, kommt mit `make sync-maynard` nach `3rdparty/GPUI/maynard`); filemar nutzt ihn von dort. Vorbild ist der
Farbdialog von Windows/Office mit zwei Reitern:

- **Standard:** ein Sechseck aus 127 sechseckigen Farbfeldern (Mitte Weiß, außen dunkler, der Farbton läuft im
  Kreis), darunter eine Reihe Grautöne von Weiß bis Schwarz. Ein Klick wählt das Feld, ein Doppelklick wählt und
  schließt mit OK.
- **Eigene:** eine Farbfläche (waagrecht der Farbton, senkrecht die Sättigung, oben voll) und daneben eine Leiste
  der Helligkeit mit Dreieck als Marke. Darunter Felder mit Pfeilen für Farbton (0–359°), Sättigung und Helligkeit
  (0–100 %), Rot, Grün und Blau (0–255) und das Hex-Feld. Die Felder nehmen Ziffern, ↑/↓ (±1), Bild auf/ab (±10)
  und das Mausrad.
- **Rechts:** OK, Abbrechen, „Auswählen…“ (Pipette: eine Farbe vom Bildschirm) und unten die Vorschau „Neu“ über
  „Aktuell“.
- Esc bricht ab, Enter ist OK, Tab läuft durch die Felder, ohne den Dialog zu verlassen. Farben, Schriftgrößen und
  Texte gibt der Gastgeber herein (filemar: aus dem Theme und den Übersetzungen).
- Zuletzt benutzte eigene Farben entfallen: das Vorbild hat sie nicht.

Domänenmodell (im Crate):

- **`Rgb8`**: die gewählte Farbe, 8 Bit je Kanal; Hex-Text nur an der Grenze (`to_hex`, `parse_hex`).
- **`Hsl`**: Farbton in Grad, Sättigung und Helligkeit 0…1.
- **`ColorState`**: hält `Rgb8` und `Hsl` zusammen. Wer RGB setzt, behält den Farbton eines Grautons (sonst sprängen
  die Marken), wer HSL setzt, bekommt das gerundete RGB.
- **`Channel`**: eine Variante je Zahlenfeld (Farbton, Sättigung, Helligkeit, Rot, Grün, Blau) mit Bereich, Lesen
  und Setzen am `ColorState`.
- **`DialogTab`**: Standard oder Eigene.
- **`Honeycomb`**: die Felder des Reiters Standard (Mittelpunkt, Größe, Farbe) und das Feld unter einem Punkt.
- **`ColorDialogEvent`**: `Chosen(Rgb8)` oder `Cancelled`.
- **`ColorDialogTheme`** und **`ColorDialogTexts`**: Farben, Größen und Texte vom Gastgeber.

In filemar: der Farbdialog öffnet sich über dem Dialog „Tag bearbeiten“ bzw. den Einstellungen (das Fenster hält
nur einen Dialog, also zeigt der offene Dialog ihn über sich); `Rgb` ↔ `Rgb8` an dieser Stelle.

Phasen, je ein Commit:

1. maynard: Crate `gpui_color_dialog` mit Modell, beiden Reitern, Feldern, OK/Abbrechen und Vorschau; in
   `MAYNARD_CRATES` aufgenommen, `make sync-maynard`.
2. filemar: das Feld „Eigene Farbe…“ im Dialog „Tag bearbeiten“ und auf der Seite Tags der Einstellungen, der
   Farbdialog darüber, die Texte in `en.po` und `de.po`.
3. Pipette „Auswählen…“: GPUI fragt das System nach einer Farbe vom Bildschirm (Linux: das Desktop-Portal
   `Screenshot.PickColor`, Windows: ein Fenster über allen Bildschirmen, das den Klick abfängt); ohne Unterstützung
   fehlt der Knopf.

Phasen 1 und 2 gebaut am 2026-12-14, vom Nutzer noch nicht ausprobiert. Das Feld „Eigene Farbe…“ ist ein Plus
hinter den neun Farben; trägt der Tag eine eigene Farbe, zeigt es statt des Plus diese Farbe mit Ring. Der Dialog
öffnet auf „Standard“, wenn die Farbe dort vorkommt, sonst auf „Eigene“; ein Klick in die Farbfläche bei Schwarz
oder Weiß setzt die Helligkeit auf 50 %, sonst bleibt sie.

Ordnerfarben gebaut am 2026-12-14: „Eigene Farbe…“ steht im Untermenü Ordnerfarbe (Liste, Seitenleiste, Tab) vor
„Keine Farbe“, im modernen Kontextmenü als Punkt mit Plus nach den neun Farben. Der Farbdialog ist dort selbst der
Dialog des Fensters (ohne dessen zweites X) und beginnt bei der Farbe des ersten Ordners (eigene oder geerbte, sonst
das Gelb des Ordnersymbols); OK färbt alle gewählten Ordner.

Phase 3 gebaut am 2026-12-14: GPUI (maynard) hat `App::can_pick_screen_color` und `App::pick_screen_color`. Linux
fragt das Portal (`Screenshot` ab Version 2, einmal je Prozess) und pickt über `PickColor`; Windows legt ein fast
durchsichtiges Fenster über alle Bildschirme (Fadenkreuz, Klick nimmt das Pixel darunter, Esc, Rechtsklick oder
Fensterwechsel bricht ab). „Auswählen…“ steht unter Abbrechen, sobald die Antwort ja ist; scheitert das Picken, geht
der Knopf weg. Eine gepickte Farbe, die nicht im Sechseck liegt, schaltet auf „Eigene“. Unter Linux mit einem
Schein-Portal auf eigenem D-Bus geprüft (Farbe kommt an, Fehler blendet den Knopf aus, ohne Portal kein Knopf); das
echte Portal unter Hyprland und das Windows-Fenster sind noch nicht ausprobiert (Windows nur per Cross-Clippy).

## 26. Befehlsleiste: zu wenig Platz bei 1600 px

Gemeldet am 2026-12-14: bei 1600 px Fensterbreite reicht der Platz in der Befehlsleiste nicht. Das geöffnete
Filterfeld wird links abgeschnitten, und „Suche speichern“ ist nicht zu sehen.

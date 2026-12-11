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

Eine neue Ansicht speziell für Ordner mit Videos:

- Große Kacheln ohne Rand und ohne Abstand dazwischen, jede zeigt das Thumbnail des Videos.
- Ein Klick auf eine Kachel spielt das Video direkt in filemar ab, ohne Ton.

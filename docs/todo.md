# Todos filemar

Offene Vorhaben. Die Nummern bleiben fest: Erledigtes wird entfernt, die übrigen Punkte behalten ihre Nummer.

## 1. Gruppieren in allen Standardansichten

Umgesetzt am 2026-12-10: „Gruppieren nach" wirkt in jeder klassischen Ansicht. Jede Gruppe beginnt in einer neuen
Zeile (Raster) bzw. in einem eigenen Block aus Spalten (Liste), darüber steht überall derselbe Kopf: Beschriftung
(bei Tags mit Punkt und in der Farbe des Tags), Anzahl klein in Grau, Linie, rechts das Icon „alle auswählen" (Strg
fügt zur Auswahl hinzu). Die Pfeiltasten springen über Gruppengrenzen in dieselbe Spalte bzw. Zeile.
Mockups: https://claude.ai/artifact/8MNHQwUrrC7Mfj1CfzGjY6

Offen:

- **Einklappen:** ein zweites Icon im Kopf klappt die Gruppe ein und aus. Dafür bekommt `GroupAction` die Variante
  `ToggleCollapsed`; eine eingeklappte Gruppe zählt in `GridGroups`/`ListGroups` null Zeilen vor den folgenden
  Gruppen, und ihre Elemente fallen aus Treffer, sichtbaren Zeilen und Tastaturnavigation heraus.
- **Mitlaufender Kopf** (zurückgestellt): eine Angabe der aktuellen Gruppe am oberen Rand, wenn der sichtbare Bereich
  mitten in einer Gruppe beginnt.
- **Ungeprüft:** Die Umsetzung ist gebaut und gelintet, aber noch nicht in der laufenden App angesehen.

## 2. Ansicht für Videoordner

Eine neue Ansicht speziell für Ordner mit Videos:

- Große Kacheln ohne Rand und ohne Abstand dazwischen, jede zeigt das Thumbnail des Videos.
- Ein Klick auf eine Kachel spielt das Video direkt in filemar ab, ohne Ton.

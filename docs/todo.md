# Todos filemar

Offene Vorhaben. Die Nummern bleiben fest: Erledigtes wird entfernt, die übrigen Punkte behalten ihre Nummer.

## 1. Gruppieren in allen Standardansichten

„Gruppieren nach" soll in jeder der klassischen Standardansichten funktionieren, nicht nur in der Detailansicht. Die
Ansichten behalten ihr bisheriges Aussehen und halten sich an die im Ordner gewählte Gruppierung.

Entschieden am 2026-12-10:

- **Umbruch:** Jede Gruppe beginnt in einer neuen Zeile (Raster: große/kleine Icons, Kacheln). Über ihrem ersten
  Element steht die Beschriftung der Gruppe als Text, z. B. das Datum oder die Größe.
- **Anzahl:** Die Beschriftung nennt die Anzahl der Elemente, klein und in einer anderen Farbe als der Text.
- **Bedienung:** Jede Beschriftung bekommt kleine Icons: „alle auswählen" sofort, Ein-/Zusammenklappen der Gruppe
  später.
- **Tags:** Bei der Gruppierung nach Tags trägt die Beschriftung die Farbe des Tags.
- **Detailansicht:** bleibt, wie sie ist.
- **Zurückgestellt:** eine mitlaufende Angabe der aktuellen Gruppe am oberen Rand, wenn der sichtbare Bereich mitten
  in einer Gruppe beginnt.

Offen: Die Listenansicht füllt Spalten von oben nach unten und scrollt seitwärts. Annahme dort: Eine Gruppe beginnt
in einer neuen Spalte, die Beschriftung steht oben in dieser Spalte.

Umsetzung über Typen statt Sonderfälle: ein Typ für die Gruppen der gezeigten Reihenfolge (erste Zeile und Länge
jeder Gruppe, mit den Fragen „welche Gruppe enthält Zeile x", „wie viele Köpfe liegen davor"), den alle drei Layouts
benutzen, und ein Typ für den Gruppenkopf (Beschriftung, Anzahl, Aktionen), den jede Ansicht gleich zeichnet.

## 2. Ansicht für Videoordner

Eine neue Ansicht speziell für Ordner mit Videos:

- Große Kacheln ohne Rand und ohne Abstand dazwischen, jede zeigt das Thumbnail des Videos.
- Ein Klick auf eine Kachel spielt das Video direkt in filemar ab, ohne Ton.

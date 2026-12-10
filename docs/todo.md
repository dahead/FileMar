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
- **Listenansicht** (füllt Spalten von oben nach unten, scrollt seitwärts): Jede Gruppe ist ein Block aus Spalten,
  die Beschriftung steht oben über dem Block.
- **Kopf:** überall derselbe: Beschriftung, Anzahl klein in Grau, Linie, rechts die Icons „alle auswählen" und
  „einklappen". Mockups: https://claude.ai/artifact/8MNHQwUrrC7Mfj1CfzGjY6

Umsetzung über Typen statt Sonderfälle:

- `GroupStarts`: die erste Zeile jeder Gruppe der gezeigten Reihenfolge, mit den Fragen „welche Gruppe enthält
  Zeile x" und „welche Zeilen hat Gruppe g". Ersetzt die nackte `Arc<[Row]>` in `Layout::Details`.
- `GridGroups` und `ListGroups`: `GroupStarts` plus die Zeilen bzw. Spalten vor jeder Gruppe, einmal pro Layout
  berechnet (hängt von der Spaltenzahl ab). `Layout::Grid` und `Layout::List` tragen sie; Position, sichtbare Zeilen
  und Treffer bleiben aus der Zeile berechnet, ohne Zustand pro Element.
- `Layout::group_head(g) -> Rect` ersetzt `group_top`, das heute nur die Detailansicht beantwortet. Das Zeichnen der
  Köpfe wandert aus den Detailzeilen in den gemeinsamen Teil und läuft für alle Layouts darüber.
- `GroupHead` zeichnet den Kopf und beantwortet, welche `GroupAction` (`SelectAll`, `ToggleCollapsed`) unter dem
  Zeiger liegt.
- `Grouping::wants` prüft „klassische Ansicht" statt „hat Spalten"; das Gruppieren selbst bleibt unverändert.
- Pfeil hoch/runter im Raster springt über Gruppengrenzen in dieselbe Spalte.
- Einklappen später: Eine eingeklappte Gruppe zählt null Zeilen vor den folgenden Gruppen.

## 2. Ansicht für Videoordner

Eine neue Ansicht speziell für Ordner mit Videos:

- Große Kacheln ohne Rand und ohne Abstand dazwischen, jede zeigt das Thumbnail des Videos.
- Ein Klick auf eine Kachel spielt das Video direkt in filemar ab, ohne Ton.

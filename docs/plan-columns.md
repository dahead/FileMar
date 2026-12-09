# Plan: Spalten als Beschreibungen in einer Registry, jede Spalte sortierbar

Status: **umgesetzt** (C1–C8), 2026-12-09. Ersetzt D26g aus `docs/plan-domain-types-execution.md`: Die Spalte „Gelöscht am“
im Papierkorb wird die erste Spalte, die nach diesem Plan entsteht (Schritt C8).

---

## 1. Ziel

Eine neue Spalte der Detailansicht entsteht an **einer** Stelle: in einem Modul, das die Spalte beschreibt (Name,
Text, Gruppe, Breiten, Ausrichtung, wo sie erscheint, was ihre Zelle zeigt und wonach sie sortiert). Dazu kommt eine
Zeile in der Spaltenliste der App, wie bei den Views, und ihre Texte in `en.po` und `de.po`. Kein anderer Code nennt
die Spalte.

Die Ansichten zeigen beliebige registrierte Spalten an. Header, Breiten, Auto-Breiten, Spaltenmenü, Einstellungen,
Sortieren (Header-Klick, Menü „Sortieren nach“, Toolbar, Befehle) und Speicherformat lesen alles aus der
Beschreibung. **Jede Spalte ist sortierbar**, auf einem Weg für alle.

## 2. Ausgangslage

`filemar_core::settings::Column` ist ein Enum mit 17 Varianten (`kinds.rs`), `filemar_fs::listing::SortKey` ein
zweites mit 9 Varianten (`sort.rs`). Eine neue Spalte ändert heute mindestens diese Stellen:

| Ort | Was dort pro Spalte steht |
|---|---|
| `filemar-core` `kinds` | Variante, `ALL` bzw. `DEFAULT`, `group`, `label`, `stored_name`, `of_stored_name` (`EVERY`) |
| `filemar-view` `rows::details` | `cell_text`-Arm, Sonderfälle im Malen (Name, Tags, Status) |
| `filemar-view` `rows::widths` | `arrange` (eigene oder Listen-Spalte), `comfortable_width`, `default_width` |
| `filemar-view` `rows::auto` | `AUTO`-Liste, Mess-Arm |
| `filemar-view` `rows::header` | `sort_key`, `header_label` (Umbenennung im Papierkorb) |
| `filemar-view` `rows::list_kind` | `after_name`, `after_hash` |
| `filemar-view` `rows::facts` | eine `RowFacts`-Methode je Spalte mit App-Daten (`result_folder`, `result_match`, `media`, `compared_hash`, `compared_checksum`) |
| `filemar` `list::annotations::media` | `shows_media` (welche Spalten Medien-Daten brauchen) |
| `filemar` `list::pane::door` | Sondertext für Status im Spaltenmenü |
| `filemar` `prefs::files` | `column as usize` als Element-ID |

Wenn sie sortierbar sein soll, kommen dazu:

| Ort | Was dort pro Sortierschlüssel steht |
|---|---|
| `filemar-fs` `listing::sort` | Variante, `label`, `start_direction`, Arm in `sort_indices_ranked` und in `Comparer::cmp`, `outer_ranks` für App-Daten |
| `filemar-fs` `listing::date_kind` | `DateKind::of_sort` |
| `filemar` `commands` | `command_id` (gespeicherte Befehlsnamen), eine Tabellenzeile je Schlüssel |
| `filemar` `app::toolbar` | ein Eintrag je Schlüssel |
| `filemar` `list::annotations` | `== SortKey::Size/Tags/Compare` für das Neusortieren, wenn Daten eintreffen |
| `filemar-view-plat` `model::sign`, Timeline | `match` über `SortKey` |

Zusammen sind das gut zwanzig `match`-Blöcke und Listen in rund 30 Dateien.

Gespeichert wird heute so (`settings.toml` und die Ordner-Looks):
- `columns = ["Name", "Modified", …]` (serde-Variantennamen von `Column`),
- `[column_widths] name = 240.0` (Kleinschreibung, `stored_name`),
- die Sortierung mit den Variantennamen von `SortKey` (`"Name"`, `"Modified"`, …), dieselben Namen wie die Spalten,
- Tastenkürzel mit Befehlsnamen aus `command_id` (`"Name"`, `"Modified"`, …).

## 3. Entwurf

### 3.1 `ColumnId` in `filemar-core`

```rust
/// A column's stable id: its name in the stored looks, widths, sort orders and shortcuts. Known to core only as a
/// name; what the column is lives in its `ColumnSpec` (filemar-view).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ColumnId(&'static str);
```

- Wie `ModeId`: Unbekannte Namen aus gespeicherten Dateien werden interniert (`ColumnId::intern`, gedeckelt). So
  überlebt eine Spalte, die nur eine neuere Version kennt, das Lesen und Zurückschreiben durch eine ältere. Die
  Ansicht überspringt Ids ohne Beschreibung, eine Sortierung nach einer unbekannten Spalte gilt als Name.
- Konstanten nur für Spalten, die Code wirklich beim Namen braucht: `ColumnId::NAME` (die Masterspalte, die die
  Restbreite bekommt, nicht ausgeblendet wird und der Gleichstand-Brecher beim Sortieren ist), `SIZE` und die vier
  Datumsspalten (Timeline, Metro, Plattformer). Alle anderen Spalten haben keine Konstante in core.
- `Columns`, `ColumnWidths`, `FolderLook::columns` und `SortOrder` speichern `ColumnId`. `SortOrder` zieht dafür von
  `filemar-fs` nach core (fs liegt unter core und kennt keine Spalten).
- `ColumnGroup` bleibt in core (Beschreibung und Einstellungen brauchen sie).

**Speicherformat unverändert:** Die Id ist der bisherige Variantenname (`"Name"`, `"Modified"`). In `column_widths`
steht wie bisher ihre Kleinschreibung. Sortierung und Befehlsnamen verwenden schon heute dieselben Namen. Damit gibt
es genau einen Namen pro Spalte, alle gespeicherten Formen folgen mechanisch daraus, alte Dateien lesen sich ohne
Migration. Neu: Ein unbekannter Name macht die Datei nicht mehr ungültig (heute schickt ein unbekannter
Variantenname die ganze `settings.toml` nach `settings.bad`).

### 3.2 `ColumnSpec` in `filemar-view`

Ein neues Modul `columns` neben `registry`, nach dem Muster von `ViewSpec`:

```rust
pub struct ColumnSpec {
    pub id: ColumnId,
    /// Message id of the header, the column menu, the settings and "Sort by".
    pub label: &'static str,
    /// Message id in the column menu when it differs (Status: "Status (cloud folders)").
    pub menu_label: Option<&'static str>,
    pub group: ColumnGroup,
    pub align: Align,
    pub widths: Widths { default: f32, comfortable: f32 },
    pub auto: AutoWidth,           // None | Sample(&'static str) | Dates | Measure(fn(&MeasureCx) -> f32)
    pub placement: Placement,
    /// Direction used when the user switches to sorting by it (dates and sizes: newest and largest first).
    pub sort_start: SortDirection,
    /// Facts the column needs read in the background (media headers, …): the list starts those workers, and when
    /// they arrive while the list is sorted by this column, it sorts again.
    pub needs: Needs,
    pub cell: &'static dyn ColumnCell,
}

pub enum Placement {
    /// The user chooses it in the folder's look (menu and settings); `when`: shown only then (Status: cloud folder).
    Look { when: fn(ListColumns) -> bool },
    /// Not part of the look: shown right after `after` when the list is what `when` says (Folder in search
    /// results, Checksum after Hash in a compare result, Deleted and Origin in the trash).
    Follows { after: ColumnId, when: fn(ListColumns) -> bool },
}

pub trait ColumnCell: Sync {
    /// The cell's text; the default painter draws it in the column's alignment.
    fn text(&self, cx: &CellCx<'_>, out: &mut String);
    /// Paints the cell itself (Name with icon and tag dots, Tags, Status); `false` = use `text`.
    fn paint(&self, _cx: &mut PaintCx<'_>) -> bool { false }
    /// The item's place in this column's order (3.5).
    fn sort_value(&self, cx: &SortCx<'_>, item: ItemIx) -> SortValue;
}
```

`CellCx` gibt der Zelle das, was heute `cell_text` hat: `ListCore`, die `ItemIx`, das `FileItem`, die Icons (für den
Typnamen) und die App-Fakten (3.4).

Damit fallen weg: `Column::ALL/DEFAULT/group/label/stored_name/of_stored_name`, `cell_text`, die Spaltenarme in
`details::paint`, `comfortable_width`, `default_width`, `AUTO` mit seinem `match`, `sort_key`, `header_label`,
`ListKind::after_name/after_hash`, `shows_media`, der Status-Sonderfall im Menü.

### 3.3 Registrierung: eine Liste in der App, wie bei den Views

Die App listet die Beschreibungen einmal, so wie sie heute die Views in `app::views` listet:

```rust
static COLUMNS: ColumnRegistry = ColumnRegistry::new(&[
    &filemar_view::columns::NAME,
    &filemar_view::columns::TYPE,
    // …
    &crate::list::columns::DELETED,
]);
```

- Die Reihenfolge der Liste ist die Reihenfolge in Menüs und Einstellungen (innerhalb der Gruppen). Es gibt also kein
  eigenes `order`-Feld.
- `ColumnRegistry` (in `filemar-view`, wie `ViewRegistry`) prüft beim ersten Zugriff, dass keine Id doppelt ist, und
  baut die Tabelle für `get(id) -> Option<&'static ColumnSpec>`. Die Views bekommen die Registry wie heute die
  View-Registry übergeben.
- Warum keine automatische Registrierung (`inventory`, „Reflection“): Sie spart pro Spalte genau diese eine Zeile.
  Dafür verteilt sie die Reihenfolge auf Felder in vielen Dateien, und welche Spalten es gibt, steht nirgends. Sie
  hängt außerdem davon ab, dass der Linker die Einträge jedes Crates mitnimmt. Die Liste ist einheitlich mit den
  Views und auf einen Blick lesbar.

### 3.4 App-Daten ohne eine Port-Methode je Spalte

Spalten wie Folder, Match, Hash, Checksum, Dimensions, Duration, Deleted und Origin lesen Daten, die nur die App hat.
Heute bekommt `RowFacts` dafür je Spalte eine Methode. Künftig:

- Diese Spalten werden in der App beschrieben (`filemar::list::columns`), neben den Daten, die sie lesen.
- `RowFacts` bekommt einmalig `fn part(&self, of: TypeId) -> Option<&dyn Any>`: die Teile der Liste, die
  `ListInfo` ausleiht, nach ihrem Typ. Die App-Spalten setzen daraus über einen einzigen Helfer
  (`ListInfo::of_facts`) ihre `ListInfo` wieder zusammen. (`as_any` auf `ListInfo` selbst geht nicht: Sie leiht
  Teile aus und ist darum nicht `'static`, wie `Any` es verlangt.)
- Die fünf spaltenspezifischen `RowFacts`-Methoden entfallen. Es bleiben `tag_names_into` (Name- und Tags-Spalte in
  `filemar-view`) und `group_label`.

Eine neue App-Spalte braucht also weder eine neue Port-Methode noch eine Änderung in `filemar-view`.

### 3.5 Sortieren: ein Weg für jede Spalte

Die heutige Sortierung rechnet schon pro Element einen `u64` aus (`SortEntry::primary`) und sortiert dann nach
(Ordner zuerst/zuletzt, `primary`, Name). Compare und Tags liefern diesen Wert bereits von außen (`outer_ranks`).
Genau dieses Verfahren wird der einzige Weg:

1. **Die Spalte liefert den Wert.** `ColumnCell::sort_value` gibt einen `SortValue` zurück:
   - `Number(u64)` für Größen, Zeiten (`Timestamp::order_key`), Ränge, Dauern, Pixelzahlen,
   - `Text(Cow<str>)` für Texte (Folder, Match, Checksum, Origin), geliehen oder von der Spalte zusammengesetzt,
   - `Missing` für Elemente ohne Wert (keine Medien-Infos, kein Löschdatum): Sie bekommen den größten Rang und
     drehen sich mit der Sortierrichtung, stehen also aufsteigend am Ende und absteigend am Anfang (wie heute schon
     Compare und Tags über `outer_ranks`).

   Die Name-Spalte liefert `Number(0)`, damit nur der Gleichstand-Brecher entscheidet.
2. **Daraus wird ein Rang.** Ein Helfer in `filemar-fs` (`listing::sort::ranks`) macht aus den Werten aller Elemente
   ein `ItemVec<u64>`. Zahlen bleiben, wie sie sind. Texte werden einmal natürlich sortiert (`natural_cmp`), und
   jedes Element bekommt den Rang seines Textes.
3. **Sortiert wird nur noch über Ränge.** `sort_indices(listing, idx, ranks, direction, folders)` und
   `merge_sorted` kennen keine Schlüssel mehr, nur `ranks`. Die Gleichstand-Regel bleibt gleich: natürlicher Name,
   dann Index. Der heiße Pfad vergleicht weiterhin `u64`-Werte in 32-Byte-Einträgen, es wird nicht langsamer.
4. **Wo das läuft:** `SortCx` enthält das `Listing` und, wenn vorhanden, die App-Fakten. Spalten, die nur das
   `Listing` brauchen (Name, Datumsspalten, Size, Type, Attributes), sortieren wie heute auch im Lese-Thread.
   Spalten mit App-Daten (`needs` nicht leer) sortieren, sobald die Daten da sind. Kommen weitere Daten an
   (Medien-Infos, Ordnergrößen, Tags, Vergleichsmarken, Prüfsummen) und die Liste ist nach einer Spalte sortiert,
   die sie braucht, sortiert sie neu. Das ersetzt die drei Sonderfälle `== SortKey::Size/Tags/Compare`.
5. **Neue Elemente** (Watcher): `merge_sorted` bekommt ihre Werte von derselben Spalte. Ein neuer Text, der zwischen
   zwei Ränge fällt, löst statt des Einfügens ein volles Sortieren aus (selten, und günstig über die Ränge).

`SortKey` und `DateKind::of_sort` entfallen. Aus der Registry entstehen:
- **Header-Klick:** jede Spalte ist anklickbar, und jede zeigt Platz für den Sortierpfeil (Auto-Breite).
- **Menü „Sortieren nach“ und Toolbar:** zeigen nur die Spalten, die die aktuelle Liste sichtbar hat: die des Looks
  (ohne die, deren `when` für diese Liste nicht gilt, z. B. Status außerhalb von Cloud-Ordnern) plus ihre
  Listen-Spalten, in der Reihenfolge des Headers. In Liste, Kacheln und Symbolen, die keinen Header zeigen, gilt
  dieselbe Auswahl, als wäre die Detailansicht aktiv. Ist die Liste nach einer Spalte sortiert, die gerade nicht
  sichtbar ist, steht sie zusätzlich mit Haken im Menü. Die festen Einträge in `commands::table` und `app::toolbar`
  entfallen.
- **Befehle:** `Cmd::SortBy(ColumnId)`. Der gespeicherte Befehlsname ist die Spalten-Id, wie heute schon
  (`SortBy` + `"Name"`), Tastenkürzel bleiben gültig.
- **Andere Ansichten:** Timeline und Plattformer fragen „ist das eine Datumsspalte, welche?“ über die Konstanten in
  core statt über `match SortKey`. Für alle anderen Spalten gilt, was heute für Compare und Tags gilt.

### 3.6 Papierkorb

- **Deleted** („Gelöscht am“): eigene Spalte, `Follows { after: Modified, when: Trash }`, Wert aus
  `TrashEntry::deleted`, sortierbar wie jede Spalte.
- **Modified** zeigt im Papierkorb wieder das echte Änderungsdatum: `read_trash` schreibt nicht mehr
  `modified: e.deleted`, sondern liest das Datum aus `TrashEntry::real`. Schließt L12.
- **Origin** („Ursprünglicher Ort“): zusätzliche Spalte, `Follows { after: Name, when: Trash }`, Wert aus
  `TrashEntry::original`. Sie zeigt, woher die Datei stammt, und ersetzt die heutige Umbenennung der Folder-Spalte
  im Papierkorb. Damit gibt es keine Header-Texte mehr, die von der Listenart abhängen.

### 3.7 Bewusst nicht in diesem Plan

- **Gruppieren:** `GroupBy` bleibt, wie es ist. Dasselbe Verfahren (gruppieren nach einer Spalte) wäre der nächste
  Schritt, ist aber ein eigener Plan.
- **Die anderen klassischen Ansichten** (Liste, Kacheln, Symbole) zeigen keine Spalten. Sie sortieren aber über
  dieselbe `SortOrder` mit `ColumnId`.

## 4. Schritte

Jeder Schritt baut, ist Clippy- und fmt-sauber und wird einzeln committet.

| Schritt | Inhalt |
|---|---|
| **C1** | `ColumnId` in core neben den Enums: `Column::id()`, `ColumnId` mit Intern, tolerantes Lesen von `Columns` und `ColumnWidths` (unbekannte Namen bleiben erhalten). Speicherformat geprüft: gleiche Bytes beim Zurückschreiben einer Referenz-`settings.toml`. |
| **C2** | `filemar-view::columns`: `ColumnSpec`, `ColumnCell`, `CellCx`, `SortCx`, `SortValue`, `Placement`, `AutoWidth`, `ColumnRegistry` mit Doppel-Prüfung; die Liste `COLUMNS` in der App, zunächst leer. Noch ohne Nutzer. |
| **C3** | Die Dateisystem-Spalten als Beschreibungen in `filemar-view`: Name, Type, Size, Attributes, Tags, Modified, Created, Accessed, Changed, Status, Compare (mit `text`, `paint`, `sort_value`). |
| **C4** | Die App-Spalten als Beschreibungen in `filemar`: Folder, Match, Dimensions, Duration, Hash, Checksum. `RowFacts::part`, die fünf Spaltenmethoden entfallen; `needs` ersetzt `shows_media`. |
| **C5** | Anzeige auf `ColumnId` + Registry umstellen: `widths`, `auto`, `header`, `header_input`, `details`, `list_kind`, Spaltenmenü (`door`), Einstellungen (`prefs::files`), `look`, `rename`, `compare_view`, Metro. Danach wird das Enum `Column` gelöscht. |
| **C6** | Sortieren über Ränge in `filemar-fs`: `SortValue`, `ranks`, `sort_indices` und `merge_sorted` mit `ranks` statt `SortKey`; `SortOrder` mit `ColumnId` nach core. Die Sortierung einer Referenzliste je bisherigem Schlüssel ergibt vorher und nachher dieselbe Reihenfolge. |
| **C7** | Sortieren für alle Spalten freischalten: Header-Klick, „Sortieren nach“ und Toolbar aus der Registry, `Cmd::SortBy(ColumnId)`, Neusortieren über `needs`, Timeline und Plattformer über die Datumskonstanten. Danach werden `SortKey` und `DateKind::of_sort` gelöscht. |
| **C8** | Papierkorb (3.6), ehemals D26g: Spalten **Deleted** und **Origin**, `read_trash` mit echtem Änderungsdatum. Schließt L12. |

**Fertig, wenn** (`rg` über `crates/`):

| Muster | Ziel |
|---|---|
| `enum Column\b`, `enum SortKey` | 0 |
| `Column::`, `SortKey::` | 0 |
| `ColumnId::` außerhalb von `columns`-Modulen und core | nur `NAME`, `SIZE` und die Datumsspalten |
| `match` über Spalten-Ids | 0 |

Kontrolle des Ziels: Der Commit C8 enthält für die zwei neuen Spalten je eine Datei, je eine Zeile in `COLUMNS`, ihre
`.po`-Einträge und sonst nur die Änderung an `read_trash`. Beide Spalten sind ohne weiteren Code sortierbar.

**Smoke-Test** (headless sway, eigene Konfiguration): Detailansicht mit allen Spalten, Spaltenmenü, Spalten
verschieben, Breiten ziehen und zurücksetzen (Doppelklick), Einstellungsseite, Sortieren nach jeder Spalte über
Header, Menü und Tastenkürzel (auch nach Dimensions und Duration, während die Medien-Infos eintreffen), Suche
(Folder, Match), Vergleich (Compare, Hash, Checksum), Papierkorb (Origin, Modified, Deleted), Timeline, Metro und
Plattformer.

## 5. Entscheidungen

- **Registrierung:** eine Liste in der App wie bei den Views, kein `inventory` (2026-12-09).
- **Papierkorb:** Deleted als eigene Spalte; Origin als zusätzliche Spalte statt der umbenannten Folder-Spalte
  (2026-12-09).
- **Sortieren:** jede Spalte, auf einem Weg über Ränge (2026-12-09).
- **„Sortieren nach“ und Toolbar:** nur die sichtbaren Spalten der aktuellen Liste (2026-12-09).
- **Elemente ohne Wert:** drehen sich mit der Sortierrichtung (2026-12-09).

## 6. Umsetzung: Abweichungen vom Entwurf

- **App-Daten (3.4):** `RowFacts::part(TypeId)` statt `as_any`, da `ListInfo` Teile ausleiht und darum nicht
  `'static` ist; `ListInfo::of_facts` setzt sie aus den Teilen wieder zusammen.
- **`ColumnWidths`:** behalten die Breiten unter dem kleingeschriebenen Namen und finden eine Id ohne Beachtung der
  Groß-/Kleinschreibung, da core die Ids der Spalten nicht mehr kennt. Speicherformat unverändert (Test mit einer
  Referenz-`settings.toml` und einem Ordner-Look).
- **`SortValue::Text`** hält ein `Cow<str>`: Folder, Origin und Checksum setzen ihren Text erst zusammen. Hash
  sortiert als Zahl (die ersten acht Bytes), damit die natürliche Ordnung keine Hex-Ziffern als Zahlen liest.
- **Type** sortiert wie bisher nach dem Rang der Endung; `ColumnCell::sort_values` rechnet die Ränge einmal für alle
  Elemente.
- **Watcher (3.5, Punkt 5):** Die Ränge werden nach jeder Änderung für alle Elemente neu berechnet, dann wird
  eingefügt; Texte behalten dabei ihre Reihenfolge untereinander, ein volles Sortieren ist nicht nötig. Spalten mit
  Listen-Fakten sortieren danach mit den Fakten neu, ebenso nach dem Lesen eines Ordners.
- **Menü und Einstellungen:** `ColumnSpec::offered` entscheidet, welche Spalten des Looks das Spaltenmenü und die
  Einstellungen anbieten (Hash im Vergleich, Status immer mit „(Cloud-Ordner)“).
- **Papierkorb:** Die Folder-Spalte erscheint dort nicht mehr; die Header-Texte hängen von keiner Listenart mehr ab.
- `DateKind::of_sort` entfiel schon mit C6, da Timeline und Plattformer ab da nach `ColumnId` fragen.

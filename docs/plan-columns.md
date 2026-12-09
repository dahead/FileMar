# Plan: Spalten als registrierte Beschreibungen statt als Enum

Status: **Entwurf**, 2026-12-09. Ersetzt D26g aus `docs/plan-domain-types-execution.md`: Die Spalte „Gelöscht am“
im Papierkorb wird die erste Spalte, die nach diesem Plan entsteht (Schritt C6).

---

## 1. Ziel

Eine neue Spalte der Detailansicht entsteht an **einer** Stelle: in einem Modul, das die Spalte beschreibt (Name,
Text, Gruppe, Breiten, Ausrichtung, Sortierung, wo sie erscheint und was ihre Zelle zeigt) und sich selbst
registriert. Kein anderer Code nennt die Spalte. Dazu kommen nur ihre Texte in `en.po` und `de.po`.

Die Ansichten zeigen beliebige registrierte Spalten an. Header, Breiten, Auto-Breiten, Spaltenmenü, Einstellungsseite
und Speicherformat lesen alles aus der Beschreibung.

## 2. Ausgangslage

`filemar_core::settings::Column` ist ein Enum mit 17 Varianten (`kinds.rs`). Wer heute eine Spalte hinzufügt, ändert
mindestens diese Stellen:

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

Das sind rund ein Dutzend `match`-Blöcke in 20 Dateien. Wegen Clippys erschöpfender Matches zwingt der Compiler
zwar zu jeder Stelle, aber die Arbeit bleibt.

Gespeichert wird heute so (`settings.toml` und die Ordner-Looks):
- `columns = ["Name", "Modified", …]` (serde-Variantennamen),
- `[column_widths] name = 240.0` (Kleinschreibung, `stored_name`).

## 3. Entwurf

### 3.1 `ColumnId` in `filemar-core`

```rust
/// A column's stable id: its name in the stored looks and widths. Known to core only as a name; what the column
/// is lives in its `ColumnSpec` (filemar-view).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ColumnId(&'static str);
```

- Wie `ModeId`: Unbekannte Namen aus gespeicherten Dateien werden interniert (`ColumnId::intern`, gedeckelt). So
  überlebt eine Spalte, die nur eine neuere Version kennt, das Lesen und Zurückschreiben durch eine ältere. Die
  Ansicht überspringt Ids ohne Beschreibung.
- Konstanten nur für Spalten, die Code wirklich beim Namen braucht: `ColumnId::NAME` (die Masterspalte, die die
  Restbreite bekommt und nicht ausgeblendet werden kann), dazu `SIZE` und die vier Datumsspalten für Timeline und
  Metro. Alle anderen Spalten haben keine Konstante in core.
- `Columns`, `ColumnWidths` und `FolderLook::columns` speichern `ColumnId`. Die Standardspalten (`DEFAULT`) bleiben
  in core als Liste von Ids.
- `ColumnGroup` bleibt in core (wird in Beschreibung und Einstellungen gebraucht).

**Speicherformat unverändert:** Die Id ist der bisherige Variantenname (`"Name"`, `"Modified"`). In `column_widths`
steht wie bisher die Kleinschreibung der Id. Damit gibt es genau einen Namen pro Spalte, beide Schreibweisen folgen
mechanisch daraus, und alte Dateien lesen sich ohne Migration. Neu: Ein unbekannter Name macht die Datei nicht mehr
ungültig (heute schickt ein unbekannter Variantenname die ganze `settings.toml` nach `settings.bad`).

### 3.2 `ColumnSpec` in `filemar-view`

Ein neues Modul `columns` neben `registry`, nach dem Muster von `ViewSpec`:

```rust
pub struct ColumnSpec {
    pub id: ColumnId,
    /// Message id of the header, the column menu and the settings.
    pub label: &'static str,
    /// Message id in the column menu when it differs (Status: "Status (cloud folders)").
    pub menu_label: Option<&'static str>,
    pub group: ColumnGroup,
    /// Position in menus and settings within the group.
    pub order: u16,
    pub align: Align,
    pub widths: Widths { default: f32, comfortable: f32 },
    pub auto: AutoWidth,           // None | Sample(&'static str) | Dates | Measure(fn(&MeasureCx) -> f32)
    pub sort: Option<SortKey>,
    pub placement: Placement,
    /// Facts the column needs read in the background (media headers, …), so the list starts those workers.
    pub needs: Needs,
    pub cell: &'static dyn ColumnCell,
}

pub enum Placement {
    /// The user chooses it in the folder's look (menu and settings); `when`: shown only then (Status: cloud folder).
    Look { when: fn(ListColumns) -> bool },
    /// Not part of the look: shown right after `after` when the list is what `when` says (Folder in search
    /// results, Checksum after Hash in a compare result, Deleted in the trash).
    Follows { after: ColumnId, when: fn(ListColumns) -> bool },
}

pub trait ColumnCell: Sync {
    /// The cell's text; the default painter draws it in the column's alignment.
    fn text(&self, cx: &CellCx<'_>, out: &mut String);
    /// Paints the cell itself (Name with icon and tag dots, Tags, Status); `false` = use `text`.
    fn paint(&self, _cx: &mut PaintCx<'_>) -> bool { false }
}
```

`CellCx` gibt der Zelle das, was heute `cell_text` hat: `ListCore`, die `ItemIx`, das `FileItem`, die Icons (für den
Typnamen) und die App-Fakten (3.4).

Damit fallen weg: `Column::ALL/DEFAULT/group/label/stored_name/of_stored_name`, `cell_text`, die Spaltenarme in
`details::paint`, `comfortable_width`, `default_width`, `AUTO` mit seinem `match`, `sort_key`, `header_label`,
`ListKind::after_name/after_hash`, `shows_media`, der Status-Sonderfall im Menü. `arrange`, `fit`, `auto`, Menü und
Einstellungen laufen über die registrierten Beschreibungen.

### 3.3 Registrierung („Reflection“)

Rust hat keine Laufzeit-Reflection. Der Ersatz, bei dem keine zentrale Liste nötig ist:

```rust
inventory::submit! { ColumnSpec { id: ColumnId::new("Deleted"), … } }
```

`filemar_view::columns::all()` sammelt beim ersten Aufruf alle eingereichten Beschreibungen, sortiert sie nach
`(group, order)` und prüft einmalig, dass keine Id doppelt ist (Panik mit beiden Namen, fällt beim ersten Start auf).
Der Zugriff `columns::get(id) -> Option<&'static ColumnSpec>` läuft über eine einmal gebaute Tabelle.

`inventory` steckt schon im Lockfile (über GPUI) und läuft unter Linux und Windows. Eine Spalte kann so in jedem
Crate liegen, das `filemar-view` kennt: die Dateisystem-Spalten in `filemar-view`, die Spalten mit App-Daten in
`filemar`.

### 3.4 App-Daten ohne eine Port-Methode je Spalte

Spalten wie Folder, Match, Hash, Checksum, Dimensions, Duration und Deleted lesen Daten, die nur die App hat. Heute
bekommt `RowFacts` dafür je Spalte eine Methode. Künftig:

- Diese Spalten werden in der App beschrieben (`filemar::list::columns`), neben den Daten, die sie lesen.
- `RowFacts` bekommt einmalig `fn as_any(&self) -> &dyn Any`. Die App-Spalten holen sich über einen einzigen Helfer
  `app_facts(cx) -> &ListInfo` ihre Daten.
- Die fünf spaltenspezifischen `RowFacts`-Methoden entfallen. Es bleiben `tag_names_into` (Name- und Tags-Spalte in
  `filemar-view`) und `group_label`.

Eine neue App-Spalte braucht also weder eine neue Port-Methode noch eine Änderung in `filemar-view`.

### 3.5 Bewusst nicht in diesem Plan

- **Sortieren:** `SortKey` bleibt ein Enum in `filemar-fs`, weil die Vergleiche heiß und parallel laufen. Die
  Beschreibung nennt nur ihren `SortKey`. Eine neue *sortierbare* Spalte braucht weiter eine `SortKey`-Variante.
  Der frühere Plan „jede Spalte sortierbar“ wurde verworfen (Commit `38a6ee83`). Falls das später doch kommen soll,
  wäre `SortKey::Column(ColumnId)` mit einer Vergleichsfunktion aus der Beschreibung der nächste Schritt.
- **Gruppieren:** `GroupBy` bleibt, wie es ist.
- **Die anderen Ansichten** (Liste, Kacheln, Symbole) zeigen keine Spalten und bleiben unberührt.

## 4. Schritte

Jeder Schritt baut, ist Clippy- und fmt-sauber und wird einzeln committet.

| Schritt | Inhalt |
|---|---|
| **C1** | `ColumnId` in core neben dem Enum: `Column::id()`, `ColumnId` mit Intern, tolerantes Lesen von `Columns` und `ColumnWidths` (unbekannte Namen bleiben erhalten). Speicherformat geprüft: gleiche Bytes beim Zurückschreiben einer Referenz-`settings.toml`. |
| **C2** | `filemar-view::columns`: `ColumnSpec`, `ColumnCell`, `CellCx`, `Placement`, `AutoWidth`, `inventory`-Registrierung, `all()`/`get()` mit Doppel-Prüfung. Noch ohne Nutzer. |
| **C3** | Die Dateisystem-Spalten als Beschreibungen in `filemar-view`: Name, Type, Size, Attributes, Tags, Modified, Created, Accessed, Changed, Status, Compare. |
| **C4** | Die App-Spalten als Beschreibungen in `filemar`: Folder, Match, Dimensions, Duration, Hash, Checksum. `RowFacts::as_any`, die fünf Spaltenmethoden entfallen; `needs` ersetzt `shows_media`. |
| **C5** | Umstellung der Nutzer auf `ColumnId` + Beschreibung: `widths`, `auto`, `header`, `header_input`, `details`, `list_kind`, Menü (`door`), Einstellungen (`prefs::files`), `look`, `rename`, `compare_view`, Timeline, Metro. Danach wird das Enum `Column` gelöscht. |
| **C6** | D26g: Papierkorb mit eigenen Spalten. Neue App-Spalten **Deleted** („Gelöscht am“, nicht sortierbar, `Follows { after: Modified, when: Trash }`) und **Original location** (`Follows { after: Name, when: Trash }`) statt der Umbenennung von Folder/Modified. `read_trash` schreibt nicht mehr `modified: e.deleted`, sondern das echte Änderungsdatum (gelesen aus `TrashEntry::real`). Schließt L12. |

**Fertig, wenn** (`rg` über `crates/`):

| Muster | Ziel |
|---|---|
| `enum Column\b` | 0 |
| `Column::` | 0 |
| `ColumnId::` außerhalb von `columns`-Modulen und core | nur `NAME`, `SIZE` und die Datumsspalten |
| `match` über Spalten-Ids | 0 |

Kontrolle des Ziels: Nach C6 enthält der Commit für „Deleted“ eine neue Datei plus die beiden `.po`-Einträge und
sonst nur die Änderung an `read_trash`.

**Smoke-Test** (headless sway, eigene Konfiguration): Detailansicht mit allen Spalten, Spaltenmenü, Spalten
verschieben, Breiten ziehen und zurücksetzen (Doppelklick), Einstellungsseite, Suche (Folder, Match), Vergleich
(Compare, Hash, Checksum), Papierkorb (Original location, Deleted), Timeline und Metro.

## 5. Offene Entscheidungen

1. **Registrierung:** `inventory` (keine zentrale Liste, wie oben) oder eine Liste der Beschreibungen in der App
   wie bei den Views (`list::view_states`), also eine Zeile mehr pro Spalte, aber ohne Link-Zeit-Mechanik.
   Empfehlung: `inventory`, weil das genau das gewünschte „per Reflection“ ist.
2. **Papierkorb:** „Original location“ als eigene Spalte (Empfehlung, keine Umbenennung mehr nach Listenart), oder
   Folder bleibt mit anderem Header.
3. **Sortieren nach „Gelöscht am“:** laut D26g-Entscheidung nicht sortierbar. Bleibt das so?

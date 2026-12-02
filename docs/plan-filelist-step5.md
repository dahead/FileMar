# Plan Step 5: `FileList` – Verhalten zu den Teilen, die es betrifft

Fünfter Plan zu Review-Punkt 3 (God Object `FileList`). Status: **noch nicht freigegeben**.

## Ausgangslage

Step 1 bis 4 sind erledigt: Effects, Lifecycle, Ordner-Cache, `shape()`, Nachrichten an ihre Besitzer,
`prepare()`/`paint()`, `pins_items()`/`stamp()`. Laut `review.md` ist der Punkt damit „erledigt, soweit es sinnvoll ist“.

Was offen ist: **182 Methoden** in `impl FileList`, verteilt über **42 Dateien**. Ein Blick darauf, worauf die größten
Dateien zugreifen:

| Datei | Methoden | Zugriffe |
|---|---|---|
| `actions` | 27 | `core` 40, `browsing` 3, `finding` 2 |
| `look` | 24 | `look` 30, `core` 20, `grouping` 6 |
| `finding::filtering` | 20 | `finding` 25, `core` 11 |
| `annotations::compare` | 14 | `core` 18, `annotations` 6 |
| `finding::search` | 13 | `core` 17, `finding` 11 |
| `annotations::tags` | 12 | `core` 16, `annotations` 7 |
| `rename` | 9 | `rename` 13, `core` 12 |

Das Muster: Fast jede Methode braucht **`ListCore` plus genau einen Teil**. Weil nur `FileList` beides hält, landet
die Methode dort. Das sind keine echten Koordinationsaufgaben, sondern Logik eines Teils, die nur zusätzlich die
gezeigten Items oder die Auswahl lesen muss.

Dazu kommen Einzeiler, die nur durchreichen (`is_remote` → `self.core.place().kind().is_remote()`).

## Ziel

- Die Logik eines Teils wird eine Methode **des Teils**, die `&ListCore` (lesend) oder Item-Indizes bekommt und ein
  Ergebnis oder `Effects` zurückgibt. Wo möglich rein und mit Tests.
- `FileList` behält, was wirklich koordiniert: Auswahl setzen, `apply(Effects)`, Events, Settings schreiben.
- Durchreicher, die nur einen Wert aus `ListCore` holen, fallen weg; die Aufrufer fragen den Wert direkt.

**Die Methodenzahl ist kein Ziel.** Sie sinkt nur wenig, von 182 auf etwa 178 (−5 in 5a, −1 in 5c, +2 Helfer in 5b). Wichtiger ist, dass die Regeln
eines Teils in diesem Teil stehen und getestet sind. Wenn ein Teilschritt das nicht leistet, lassen wir ihn weg.

Kein Verhalten ändert sich.

| Teil | Thema | Wirkung |
|---|---|---|
| 5a | Ort und Auswahl: Durchreicher weg | −5 Methoden, Aufrufer lesen `PlaceKind` und `SelectionSummary` direkt |
| 5b | Compare: Unterschiede finden im Teil | `go_to_difference`, `select_differences`, `difference_paths` werden Wrapper um reine, getestete Funktionen |
| 5c | Look: Regeln in `LookState` | `shows`, `folder_view_state`, der Settings-Abgleich von `sync_look` werden reine Methoden mit Tests |

Reihenfolge: 5a zuerst (mechanisch, berührt die meisten Aufrufer), danach 5b und 5c unabhängig voneinander.

Nicht im Plan: die Filter-Abfragen (`is_filtered`, `filter_marked`, `compiled_filter`, `top_extensions`). Sie sind
schon Einzeiler, die an `info()`, die Registry oder `filemar_fs::listing` weitergeben; sie zu verschieben brächte nichts.

---

## 5a Ort und Auswahl

### Ort

Drei Methoden reichen nur `PlaceKind` durch. Aufrufer: `is_read_only` 16, `is_remote` 25, `has_local_items` 18.

```rust vorher list::actions
/// Items inside a ZIP file (and virtual folders) cannot be changed.
pub(crate) fn is_read_only(&self) -> bool {
    !self.core.place().kind().takes_items()
}

pub(crate) fn is_remote(&self) -> bool {
    self.core.place().kind().is_remote()
}

pub(crate) fn has_local_items(&self) -> bool {
    self.core.place().kind().items_local()
}

// Aufrufer (app::item_actions)
let (local, ro) = (l.has_local_items(), l.is_read_only());
```

```rust nachher list::actions
/// What kind of place the list shows (local, in an archive, on a server, virtual).
pub(crate) fn place_kind(&self) -> PlaceKind {
    self.core.place().kind()
}

// Aufrufer (app::item_actions)
let place = l.place_kind();
let (local, ro) = (place.items_local(), !place.takes_items());
```

Die Doku zu „read only“ und „remote“ wandert an die Methoden von `PlaceKind` in `filemar_fs::path`, wo sie
hingehört.

### Auswahl

`selected_archives`, `selected_folders` und `can_extract` lesen nur `selection_summary()`.

```rust vorher list::actions
pub(crate) fn selected_archives(&self) -> usize {
    self.selection_summary().archives
}

pub(crate) fn can_extract(&self) -> bool {
    self.selected_archives() > 0 && !self.is_remote() && !self.core.place().kind().in_archive()
}

pub(crate) fn selected_folders(&self) -> usize {
    self.selection_summary().folders
}
```

```rust nachher list::annotations::summary
impl SelectionSummary {
    /// Extract here / to can run: archives are selected, on this computer and not inside another archive (an
    /// archive in an archive is not unpacked from there).
    pub(crate) fn can_extract(&self, place: PlaceKind) -> bool {
        self.archives > 0 && !place.is_remote() && !place.in_archive()
    }
}

// Aufrufer
Cmd::ExtractHere | Cmd::ExtractTo => l.selection_summary().can_extract(l.place_kind()),
Source::List(l) => l.selection_summary().folders,
```

`has_selection` und `selected_count` bleiben: billig, 29 Aufrufer, und `selected_count` zählt die Auswahl unter dem
Ordner mit, was `SelectionSummary` nicht abdeckt.

Bilanz 5a: −5 Methoden, `SelectionSummary::can_extract` bekommt einen Test.

## 5b Compare: Unterschiede finden im Teil

Drei Methoden suchen in den gezeigten Items nach Marken und ändern dann die Auswahl. Das Suchen ist Logik von
`CompareMarks`, das Auswählen ist Sache der Liste.

```rust vorher list::annotations::compare
pub(crate) fn go_to_difference(&mut self, forward: bool, cx: &mut gpui::Context<Self>) {
    let Some(marks) = self.marks() else { return };
    let differs = |r: &usize| marks.get(self.core.shown().view()[*r]).is_some_and(|&k| k != CompareMark::Same);
    let at = self.core.sel().cursor().and_then(|item| row_of(self.core.shown().view(), item));
    let found = if forward {
        (at.map_or(0, |r| r + 1)..self.core.shown().view().len()).find(differs)
    } else {
        (0..at.unwrap_or(self.core.shown().view().len())).rev().find(differs)
    };
    match found {
        Some(row) => {
            let item = self.core.shown().view()[row];
            self.core.sel_mut().select_only(item);
            self.core.viewport_mut().scroll_mut().to_item = Some(item);
            self.core.viewport_mut().set_keyboard_focus(true);
            cx.notify();
        }
        None => self.show_message(t("list.no_more_differences").to_owned(), false, cx),
    }
}

pub(crate) fn select_differences(&mut self, cx: &mut gpui::Context<Self>) {
    let Some(marks) = self.marks() else { return };
    let items: Vec<ItemIx> = self.core.shown().view().iter().copied()
        .filter(|&i| marks.get(i).is_some_and(|k| k.differs())).collect();
    self.core.sel_mut().clear();
    for item in items {
        self.core.sel_mut().set(item, true);
    }
    cx.notify();
}
```

```rust nachher list::annotations::compare_marks
impl CompareMarks {
    /// The next (`forward`) or previous shown item that is not the same as on the other side, counted from the
    /// row of `cursor` (from the start or the end without one). `None` past the last one or without valid marks.
    pub(in crate::list) fn next_difference(
        &self,
        now: IndexStamp,
        view: &[ItemIx],
        cursor: Option<ItemIx>,
        forward: bool,
    ) -> Option<ItemIx> { /* … wie heute, ohne self.core … */ }

    /// The shown items worth copying to the other side (only here, newer, different).
    pub(in crate::list) fn differences<'a>(
        &'a self,
        now: IndexStamp,
        view: &'a [ItemIx],
    ) -> impl Iterator<Item = ItemIx> + 'a { /* … */ }
}
```

```rust nachher list::annotations::compare
pub(crate) fn go_to_difference(&mut self, forward: bool, cx: &mut gpui::Context<Self>) {
    let found = self.annotations.compare().next_difference(
        self.core.content().index_stamp(),
        self.core.shown().view(),
        self.core.sel().cursor(),
        forward,
    );
    match found {
        Some(item) => self.focus_item(item, cx),
        None => self.show_message(t("list.no_more_differences").to_owned(), false, cx),
    }
}

pub(crate) fn select_differences(&mut self, cx: &mut gpui::Context<Self>) {
    let items: Vec<ItemIx> = self.annotations.compare()
        .differences(self.core.content().index_stamp(), self.core.shown().view())
        .collect();
    self.select_items(&items, cx);
}
```

`focus_item` (nur dieses Item, hinscrollen, Tastaturfokus) und `select_items` (genau diese Items) sind neue,
allgemeine Methoden in `list::actions`. `focus_item` ersetzt dieselben Zeilen, die heute auch in
`focus_items` (Pfeil runter im Suchfeld) stehen.

Tests (`compare_marks::tests`): vorwärts/rückwärts ab Cursor, ohne Cursor, am Ende `None`, `Same` wird
übersprungen, veraltete Marken (falscher `IndexStamp`) liefern nichts.

Die Lese-Wrapper `compare_show`, `compare_progress`, `compare_totals` haben je einen oder zwei Aufrufer
(`app::compare_bar`, `app::compare`). Sie bleiben, weil `CompareMarks` außerhalb von `list` nicht sichtbar ist
und es auch nicht werden soll.

## 5c Look: Regeln in `LookState`

`look.rs` hat 24 Methoden auf `FileList`. Einige vergleichen nur Looks, das ist Logik von `LookState`.

```rust vorher list::look
fn shows(&self, look: &Look) -> bool {
    look.view == self.core.mode()
        && look.sort == self.core.shown().sort()
        && look.group_by == self.grouping.by()
        && look.views == self.look.views
}

pub(crate) fn folder_view_state(&self) -> FolderViewState {
    match &self.look.saved {
        _ if self.look.fixed => FolderViewState::Unavailable,
        None => FolderViewState::Unsaved,
        Some(look) if self.shows(look) => FolderViewState::Saved,
        Some(_) => FolderViewState::Changed,
    }
}

pub(super) fn sync_look(&mut self, views: &mut ViewStates, cx: &mut Context<Self>) {
    let shared = Shared::get(cx);
    if self.look.fixed || self.look.seen_version == shared.settings_version() {
        return;
    }
    self.look.seen_version = shared.settings_version();
    let saved = shared.settings().saved_look(self.core.folder(), path_case());
    if saved == self.look.saved.as_ref() {
        return;
    }
    self.look.saved = saved.cloned();
    if let Some(look) = self.look.saved.clone().filter(|l| !self.shows(l)) {
        // … anwenden
    }
    cx.notify();
}
```

```rust nachher list::look
impl LookState {
    /// Whether the saved look of the shown folder is `current`, or what else.
    pub(super) fn folder_state(&self, current: &Look) -> FolderViewState {
        match &self.saved {
            _ if self.fixed => FolderViewState::Unavailable,
            None => FolderViewState::Unsaved,
            Some(look) if look == current => FolderViewState::Saved,
            Some(_) => FolderViewState::Changed,
        }
    }

    /// Follows the settings at `version`: takes the saved look of `folder` and returns it when it changed and
    /// differs from `current` (the list has to show it), `Some(None)` when only the saved look changed.
    pub(super) fn follow(
        &mut self,
        settings: &Settings,
        version: u64,
        folder: &Path,
        current: &Look,
    ) -> Option<Option<Look>> { /* … */ }
}

impl FileList {
    pub(crate) fn folder_view_state(&self) -> FolderViewState {
        self.look.folder_state(&self.current_look())
    }

    pub(super) fn sync_look(&mut self, views: &mut ViewStates, cx: &mut Context<Self>) {
        let (settings, version) = (SettingsStore::read(cx), SettingsStore::version(cx));
        let current = self.current_look();
        let Some(changed) = self.look.follow(settings, version, self.core.folder(), &current) else { return };
        if let Some(look) = changed {
            self.apply_look_changes(views, &current, look, false, cx);
            cx.emit(ListEvent::LookChanged);
        }
        cx.notify();
    }
}
```

`shows()` fällt weg: `current_look()` baut einen `Look` (ein `Clone` der `ViewSections`, ein `Arc` pro Abschnitt),
und `==` vergleicht ihn. `folder_view_state` läuft einmal pro Frame der Toolbar. Wenn sich der `Clone` im Profil
zeigt, bekommt `LookState` stattdessen `shows(&self, current: LookRef<'_>)` mit Referenzen.

`SettingsStore` setzt Plan „`Shared` aufteilen“ (2e) voraus. Ohne den bleibt es bei `Shared::get(cx)`.

Tests (`look::tests`): `folder_state` für fixed/unsaved/saved/changed; `follow` bei gleicher Version (nichts), bei
neuer Version mit gleichem gespeicherten Look (nichts), mit anderem Look (`Some(Some(_))`), mit vergessenem Look
(`Some(None)`).

---

## Commits und Prüfung

1. `5a` place_kind und SelectionSummary statt Durchreicher
2. `5b` Unterschiede finden in CompareMarks, mit Tests
3. `5c` LookState::folder_state und follow, mit Tests

Nach jedem Schritt: `cargo build`, `cargo clippy --workspace`, `cargo test --workspace`. Von Hand: Vergleichsansicht
(nächster/vorheriger Unterschied, „Unterschiede auswählen“), Ordneransicht speichern/vergessen in zwei Fenstern,
Filter mit Ansichtswechsel (Details ↔ Treemap), Entpacken-Befehl in ZIP, auf Server, lokal.

## Danach

- Stand in `review.md` nachtragen (≈ 178 Methoden, neue Tests für Compare und Look).
- Was dann bleibt, ist Koordination und die API für den Fenstercode: Navigation, Auswahl, Commands, Events. Weiter
  zu zerlegen würde nur Weiterleitungen erzeugen, das wäre das Middle-Man-Problem aus Review-Punkt 6. Hier
  aufhören.

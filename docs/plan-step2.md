# Plan Step 2: Lifecycle

Zweiter Schritt beim Zerlegen von `FileList` (Review-Punkt 3). Status: **umgesetzt** (Commits 2a und 2b), manuelle Prüfung offen.

## Ziel

`show_folder`, `start_loading`, die Suche und `unload` setzen heute jeden Teil von Hand zurück. Danach meldet
`FileList` nur noch, *was* passiert ist, und jeder Teil räumt selbst auf. Kein geändertes Verhalten.

## Neu: Modul `list::lifecycle`

```rust
pub(in crate::list) enum Lifecycle {
    /// Another folder is shown; what could be kept went into the folder cache already.
    FolderLeft,
    /// The items are replaced from scratch: old indices name other items or none.
    ItemsCleared(Cleared),
    /// The memory budget dropped the items.
    Unloaded,
}

pub(in crate::list) enum Cleared { Read, Search, Gone }

impl FileList {
    fn lifecycle(&mut self, ev: Lifecycle) {
        self.finding.on_lifecycle(ev);
        self.annotations.on_lifecycle(ev);
        self.browsing.on_lifecycle(ev);
        self.rename.on_lifecycle(ev);
    }

    fn clear_items(&mut self, why: Cleared) {
        self.take_listing();
        self.core.content_mut().reset_names();
        self.core.shown_mut().order_mut().clear();
        self.core.shown_mut().view_mut().clear();
        self.core.sel_mut().reset(0);
        self.lifecycle(Lifecycle::ItemsCleared(why));
    }
}
```

## Commit 2a: `show_folder` meldet `FolderLeft`

Vorher (browsing/nav, `show_folder`):

```rust
self.broadcast(views, ListChange::Leaving(&folder), cx);
if self.finding.take_results().is_some() {
    self.core.set_folder(Place::default());
}
self.finding.restore_scope();
self.finding.reset();
if !case.same_path(self.core.folder(), &folder) {
    self.deep_clear();
}
let unloaded = self.browsing.is_unloaded();
self.core.viewport_mut().scroll_mut().after_load = None;
if !unloaded {
    self.stash();
}
*self.core.sel_mut() = Default::default();
drop(self.annotations.compared_mut().take());
drop(self.annotations.virtual_items_mut().take_paths());
self.browsing.leave();
let case = filemar_platform::current().path_case();
self.annotations.places_mut().leave();
self.rename.end();
```

Nachher:

```rust
self.broadcast(views, ListChange::Leaving(&folder), cx);
// Search results are not cached: no stash below.
if self.finding.in_search() {
    self.core.set_folder(Place::default());
}
if !case.same_path(self.core.folder(), &folder) {
    self.deep_clear();
}
let unloaded = self.browsing.is_unloaded();
self.core.viewport_mut().scroll_mut().after_load = None;
if !unloaded {
    self.stash();
}
*self.core.sel_mut() = Default::default();
// After the stash, which keeps the compare result and the tag paths of a complete listing.
self.lifecycle(Lifecycle::FolderLeft);
```

**Reihenfolge-Falle:** `stash()` holt sich Compare-Ergebnis und Tag-Pfade, **bevor** annotations sie wegwirft.
Darum kommt der Broadcast **nach** `stash()`. Vorher wird nur `finding.in_search()` gefragt. `stash` liest finding
nicht, `finding.reset` darf also nach hinten.

## Commit 2a: die Handler in den Teilen

Vorher: `show_folder` ruft `Finding::restore_scope`, `reset`, `take_results`, greift über `compared_mut`,
`virtual_items_mut`, `places_mut` in Annotations hinein und ruft `Browsing::leave` und `RenameEditor::end`.

Nachher:

```rust
impl Finding {
    pub(in crate::list) fn on_lifecycle(&mut self, ev: Lifecycle) {
        if ev == Lifecycle::FolderLeft {
            drop(self.results.take()); // stops a running search
            self.restore_scope();
            self.reset();
        }
    }
}

impl Annotations {
    pub(in crate::list) fn on_lifecycle(&mut self, ev: Lifecycle) {
        match ev {
            Lifecycle::FolderLeft => {
                // Not stashed (still loading, an error).
                drop(self.compared.take());
                drop(self.virtual_items.take_paths());
                self.places.leave();
            }
            // Keyed by the indices of the old items.
            Lifecycle::ItemsCleared(Cleared::Read | Cleared::Search) => self.colors.clear(),
            Lifecycle::ItemsCleared(Cleared::Gone) => {}
            Lifecycle::Unloaded => {
                self.facts.stop_sizes();
                self.compare = CompareMarks::default();
            }
        }
    }
}

impl Browsing {
    pub(in crate::list) fn on_lifecycle(&mut self, ev: Lifecycle) {
        match ev {
            Lifecycle::FolderLeft => self.leave(),
            // The read stops; the error and the message go.
            Lifecycle::ItemsCleared(Cleared::Search) => self.clear(),
            _ => {}
        }
    }
}

impl RenameEditor {
    pub(super) fn on_lifecycle(&mut self, ev: Lifecycle) {
        match ev {
            Lifecycle::FolderLeft | Lifecycle::ItemsCleared(_) => self.end(),
            // unload skips a list with a rename open
            Lifecycle::Unloaded => {}
        }
    }
}
```

Danach privat: `Finding::restore_scope`, `Browsing::leave`, `Browsing::clear`, `Annotations::unload` (entfällt).

## Commit 2b: `clear_items` statt drei Kopien

`start_loading(keep = false)` vorher:

```rust
if !keep {
    self.take_listing();
    self.core.content_mut().reset_names();
    self.core.shown_mut().order_mut().clear();
    self.core.shown_mut().view_mut().clear();
    self.core.sel_mut().reset(0);
    self.core.content_mut().new_load();
    self.rename.end();
    *self.core.pointer_mut() = Default::default();
    self.annotations.colors_mut().clear();
}
```

Nachher:

```rust
if !keep {
    self.clear_items(Cleared::Read);
    self.core.content_mut().new_load();
    // A reload keeps a press and a rubber band in progress; a read from scratch does not.
    *self.core.pointer_mut() = Default::default();
}
```

`begin_results` (finding/search) vorher:

```rust
// The read stops; the error and the message go.
self.browsing.clear();
self.take_listing();
self.core.content_mut().reset_names();
self.core.shown_mut().order_mut().clear();
self.core.shown_mut().view_mut().clear();
self.core.sel_mut().reset(0);
self.rename.end();
// Keyed by the indices of the folder's items, not of the hits.
self.annotations.colors_mut().clear();
self.core.content_mut().new_load();
self.core.viewport_mut().scroll_mut().reset_to = Some(V2::ZERO);
```

Nachher:

```rust
self.clear_items(Cleared::Search);
self.core.content_mut().new_load();
self.core.viewport_mut().scroll_mut().reset_to = Some(V2::ZERO);
```

`open_saved_search`, gespeicherte Suche weg (finding/saved_view) vorher:

```rust
drop(self.finding.take_results());
self.browsing.fail(t(note).to_owned());
self.take_listing();
self.core.content_mut().reset_names();
self.core.shown_mut().order_mut().clear();
self.core.shown_mut().view_mut().clear();
self.core.sel_mut().reset(0);
```

Nachher:

```rust
drop(self.finding.take_results());
self.browsing.fail(t(note).to_owned());
self.clear_items(Cleared::Gone);
```

## Commit 2b: `unload` meldet `Unloaded`

Vorher (browsing/budget):

```rust
self.browsing.unload(self.core.viewport().scroll().offset, selected);
self.annotations.unload();
self.take_listing();
*self.core.shown_mut().order_mut() = Vec::new();
// ...
```

Nachher:

```rust
self.browsing.unload(self.core.viewport().scroll().offset, selected);
self.lifecycle(Lifecycle::Unloaded);
self.take_listing();
*self.core.shown_mut().order_mut() = Vec::new();
// ...
```

`browsing.unload` bleibt ein direkter Aufruf (übergibt Scroll-Position und Auswahl). Das Leeren bleibt hier:
`Vec::new()` gibt den Speicher frei, `clear()` würde ihn behalten.

## Übersicht

| Teil | `FolderLeft` | `ItemsCleared` | `Unloaded` |
|---|---|---|---|
| Finding | Ergebnisse weg, `restore_scope`, `reset` | – | – |
| Annotations | `compared.take`, `take_paths`, `places.leave` | `colors.clear` bei `Read` und `Search` | Größen stoppen, Compare-Marken weg |
| Browsing | `leave` | `clear` bei `Search` | – |
| RenameEditor | `end` | `end` | – |
| FileList (Core) | `deep_clear`, stash, Auswahl | Pointer-Reset bei `Read` | `browsing.unload`, Einträge freigeben |

Kein Lifecycle-Ereignis: `finding.reset` in `show_from_outside` im selben Ordner (nur Filter-Reset).

**Entscheidung:** Rückgabe `()` statt `Effects`. Kein heutiger Reset braucht einen Folgeschritt, und `show_folder`
sortiert oder baut ohnehin selbst neu. Sobald ein Teil wirklich etwas auslösen muss, wird auf `Effects` umgestellt.

## Commits und Prüfung

1. **2a:** `Lifecycle` + `FolderLeft`, die vier Handler, `show_folder` umgestellt.
2. **2b:** `ItemsCleared` + `clear_items` (start_loading, begin_results, saved_view), `Unloaded` (budget).

Jeweils `cargo fmt` und `cargo clippy --workspace` ohne Warnungen. Unit-Tests für `on_lifecycle` von `Finding`
und `RenameEditor`, die sich ohne GPUI erzeugen lassen. Keine Datei über 600 Zeilen.

Manuell:

- Ordner wechseln, dann Zurück und Vor: Auswahl und Scroll-Position kommen wieder
- Aus Suchergebnissen wegnavigieren; Suche verlassen, der Text im Suchfeld bleibt
- Gespeicherte Suche öffnen und verlassen: der Suchbereich kommt zurück; gelöschte gespeicherte Suche
- Compare-Ansicht und virtuellen Tag-Ordner verlassen und mit Zurück öffnen: die Daten sind wieder da
- Mit offenem F2-Umbenennen navigieren
- Hintergrund-Tab über 32 MB, damit er entladen wird, dann wieder anzeigen
- Aktualisieren, während der Ordner noch lädt

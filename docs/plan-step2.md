# Plan Step 2: Lifecycle

Zweiter Schritt beim Zerlegen von `FileList` (Review-Punkt 3). Status: **noch nicht freigegeben**.

## Ziel

`show_folder`, `start_loading`, die Suche und `unload` setzen heute jeden Teil von Hand zurück. Danach meldet
`FileList` nur noch, *was* passiert ist, und jeder Teil räumt selbst auf. Kein geändertes Verhalten.

## Heutige Reset-Stellen

| Stelle | Was zurückgesetzt wird |
|---|---|
| `show_folder` (browsing/nav) | finding (`take_results`, `restore_scope`, `reset`), `deep_clear`, annotations (`compared.take`, `virtual_items.take_paths`, `places.leave`), `browsing.leave`, `rename.end` |
| `start_loading(keep = false)` (browsing/nav) | Listing, Order, View, Sel leeren; `rename.end`, Pointer, `colors.clear` |
| `begin_results` (finding/search) | `browsing.clear`, gleiches Leeren, `rename.end`, `colors.clear` |
| gespeicherte Suche weg (finding/saved_view) | `browsing.fail`, gleiches Leeren |
| `unload` (browsing/budget) | `browsing.unload(scroll, selected)`, `annotations.unload`, Leeren mit `Vec::new()` (gibt Speicher frei) |

## Reihenfolge-Falle

`stash()` holt sich Compare-Ergebnis und Tag-Pfade, **bevor** annotations sie wegwirft. Darum gibt es nur einen
Broadcast, und zwar **nach** `stash()`. Vor `stash()` bleibt nur
`if self.finding.in_search() { core.set_folder(default) }` (ersetzt `take_results().is_some()`).
`stash` liest finding nicht, `finding.reset` darf also nach hinten.

## Entwurf: neues Modul `list::lifecycle`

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
}
```

Handler je Teil (1:1 aus dem heutigen Code):

| Teil | `FolderLeft` | `ItemsCleared` | `Unloaded` |
|---|---|---|---|
| Finding | Ergebnisse weg, `restore_scope`, `reset` | – | – |
| Annotations | `compared.take`, `take_paths`, `places.leave` | `colors.clear` bei `Read` und `Search` | heutiges `unload()` |
| Browsing | `leave` | `clear` bei `Search` | – |
| RenameEditor | `end` | `end` | – |

Bleibt in `FileList`:
- `deep_clear` und der Pointer-Reset (Core, kein Teil)
- `browsing.unload(scroll, selected)` (übergibt Daten, kein Reset)
- `show_from_outside` mit `finding.reset` im selben Ordner (Filter-Reset, kein Lifecycle)

Duplikat raus: `fn clear_items(&mut self, why: Cleared)` = take_listing, reset_names, order/view leeren, sel reset,
dann `lifecycle(ItemsCleared(why))`. Ersetzt die drei Kopien. `unload` bleibt separat (`Vec::new()` für den
Speicher).

Danach privat statt `pub(in crate::list)`: `Finding::restore_scope`, `Browsing::leave`, `Browsing::clear`,
`Annotations::unload`.

**Entscheidung:** Rückgabe `()` statt `Effects`. Kein heutiger Reset braucht einen Folgeschritt, und `show_folder`
sortiert oder baut ohnehin selbst neu. Sobald ein Teil wirklich etwas auslösen muss, wird auf `Effects` umgestellt.

## Commits

1. **2a:** `Lifecycle` + `FolderLeft`, die Handler, `show_folder` umgestellt.
2. **2b:** `ItemsCleared` + `clear_items` (start_loading, begin_results, saved_view), `Unloaded` (budget).

Jeweils `cargo fmt` und `cargo clippy --workspace` ohne Warnungen. Unit-Tests für `on_lifecycle` von `Finding`
und `RenameEditor`, die sich ohne GPUI erzeugen lassen. Keine Datei über 600 Zeilen.

## Manuelle Prüfung

- Ordner wechseln, dann Zurück und Vor: Auswahl und Scroll-Position kommen wieder
- Aus Suchergebnissen wegnavigieren; Suche verlassen, der Text im Suchfeld bleibt
- Gespeicherte Suche öffnen und verlassen: der Suchbereich kommt zurück; gelöschte gespeicherte Suche
- Compare-Ansicht und virtuellen Tag-Ordner verlassen und mit Zurück öffnen: die Daten sind wieder da
- Mit offenem F2-Umbenennen navigieren
- Hintergrund-Tab über 32 MB, damit er entladen wird, dann wieder anzeigen
- Aktualisieren, während der Ordner noch lädt

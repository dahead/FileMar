# Plan: Verkapselung von `ListCore`, `ViewHost` und `ViewCx` (Review Punkt 5)

Status: **in Arbeit**, begonnen 2026-12-09.

## 1. Ausgangslage

- `ListCore` hat zu jedem Teil einen Getter und ein `_mut` (`content_mut`, `shown_mut`, `sel_mut`, `deep_mut`,
  `viewport_mut`, `pointer_mut`) und dazu `parts()`. Damit sind die Teile faktisch öffentliche Felder.
  Die Invarianten zwischen ihnen hält heute die App von Hand, an jeder Stelle neu:
  - Die Auswahl ist so lang wie die Items (`sel.resize`/`reset` nach jedem `append`, `apply_changes`, Ersetzen).
  - Entfernte Items sind nicht ausgewählt und nicht der Cursor.
  - Nach jedem Wechsel der Items wird der Namens-Cache verworfen (`reset_names`).
  - Nach dem Neubau der Anzeige bleibt nur Angezeigtes ausgewählt (`keep_only`).
  - Ein `Shift`-Bereich, „alles auswählen“ und „umkehren“ brauchen die angezeigte Reihenfolge, daher `parts()`.
- `ViewHost` gibt den Views `Settings` (nur lesend) und die ganze `Session` (nur lesend). Geändert wird schon nur über
  `change_views`. Von der `Session` liest eine einzige Stelle die zuletzt besuchten Ordner.
- `ViewCx` leitet rund 30 Methoden an `ListFacts` weiter. Sechs davon ruft keine View auf (`item_at`, `place`,
  `is_unreachable`, `folder_size_known`, `filter_text`, `has_quick_filter`). Die Weiterleitungen, die den Core
  dazugeben (`display_name(&core, i)` …), sind ein Adapter: `ListFacts` kann den Core nicht selbst halten, weil die
  View ihn im selben Aufruf ändert. Die übrigen geben nur Zustände der Liste weiter, die nichts vom Core brauchen.

## 2. Ziel

- `ListCore` ändert seine Teile nur über benannte Operationen, die die Invarianten selbst halten. Von außen sind
  `Content`, `Shown` und `Selection` nur lesbar.
- `Viewport`, `PointerState` und `DeepSelection` bleiben mit `_mut` erreichbar: Sie sind Zustand der Views ohne
  Abhängigkeit zu den anderen Teilen (Geometrie des letzten Malens, Zeiger, Auswahl der Bibliothek unterhalb des
  Ordners). Das wird im Modul-Kommentar begründet.
- `ViewHost` gibt keine `Session` mehr, nur noch `recent_folders`. `settings()` bleibt lesend: Die Views lesen über
  80-mal verstreute Felder (Animationen, Tastenbelegung, ihre eigenen Abschnitte), eine Schmalstelle dafür wäre nur
  eine Kopie von `Settings`.
- `ViewCx` leitet nur noch weiter, was den Core braucht. Was die Liste ohne Core weiß, ist ein Datenwert
  (`ListStatus`), den die View direkt liest. Unbenutzte Methoden entfallen.

## 3. Schritte

### E1 `ViewHost` ohne `Session` – erledigt
- `ViewHost::session` → `ViewHost::recent_folders(cx) -> &RecentPlaces`; der Finder liest nur das.

E2 bis E4 hängen zusammen (die Items, ihre Reihenfolge und die Auswahl ändern sich gemeinsam) und wurden in einem
Schritt umgesetzt.

### E2 `Content` nur lesbar – erledigt
- Die Caches, die Views beim Lesen füllen, werden Operationen von `ListCore`: `lookup(name)`,
  `resolve_named(&mut NamedRef)`, `icon_generation(icons)`.
- Was die Items ändert, wird eine Operation von `ListCore`, die Namens-Cache, Reihenfolge und Auswahl mitnimmt:
  - `append_items(batch) -> Range` (Batches eines Lesens, Suchtreffer): Namen neu, Auswahl wächst mit.
  - `replace_items(listing, order) -> Arc<Listing>` (Ende eines Lesens), `take_items() -> Items` und
    `restore_items(Items)` (Ordner-Cache; `CoreStash` hält `Items`), `clear_items()` (Entladen, Leeren) und
    `forget_selection()` (beim Verlassen eines Ordners, der nicht in den Cache geht).
  - `apply_changes(…)` (Watcher): entfernte Items verlassen Auswahl und Cursor.
  - `replace_item(i, name, meta)` (Umbenennen in Suchergebnissen).
  - `remove_items(gone)` (Suchtreffer, die es nicht mehr gibt).
  - `edit_items(f)` für Änderungen, die die Indizes und die Zahl der Items behalten (Größen, Metadaten).
- `content_mut` entfällt; die ändernden Methoden von `Content` sind nur noch im Modul `core` erreichbar.

### E3 `Shown` nur lesbar – erledigt
- `set_sort`, `set_show_hidden`, `set_folders` als Operationen von `ListCore`.
- `change_order(f)` ändert die Reihenfolge aller Items. Die angezeigten Items nimmt `take_shown()` zum Neubau
  heraus (ihr Speicher bleibt), `set_shown(view)` zeigt sie und nimmt Nicht-Angezeigtes aus der Auswahl. Das
  Gruppieren arbeitet auf der herausgenommenen Reihenfolge.
- `shown_mut` und `parts()` entfallen.

### E4 Auswahl über `Selecting` – erledigt
- `ListCore::select() -> Selecting<'_>` hält die Auswahl und die angezeigte Reihenfolge: `clear`, `set`,
  `exactly`, `only`, `toggle`, `pick`, `set_cursor`, `set_anchor`, `range(row, mode)`, `range_in(order, …)` (die
  Timeline in ihrer eigenen Reihenfolge), `all()`, `invert()`, das Band. `resize`, `reset` und `keep_only` sind dort
  nicht erreichbar.
- `sel_mut` entfällt.

### E5 `ViewCx` ohne Middle Man
- Die sechs unbenutzten Weiterleitungen entfallen (und in `ListFacts`, was sonst niemand braucht).
- `ListStatus` (Suche, Filter, Fehler, Speicherplatz, Type-Ahead, Suchmarken, Zahl der bekannten Ordnergrößen) ist
  ein Wert, den `ListInfo` pro Aufruf baut; die View liest ihn über `vcx.status()`.
- `ViewCx` behält die Methoden, die den Core dazugeben.

### E6 Abschluss
- Review Punkt 5 auf erledigt, Plan löschen.

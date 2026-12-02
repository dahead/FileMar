# Plan Step 3: Ordner-Cache

Dritter Schritt beim Zerlegen von `FileList` (Review-Punkt 3). Status: **noch nicht freigegeben**.

## Ziel

Heute baut `stash()` den `Snapshot` selbst und greift dafür in Annotations (`compared_mut().take()`,
`virtual_items_mut().take_paths()`) und in Browsing (`disk()`) hinein. Beim Zurückholen schreibt `show_folder` die
Teile wieder von Hand (`compared_mut()`, `set_paths`, `set_disk`). Danach liefert jeder Teil seinen eigenen Anteil
am Snapshot und übernimmt ihn wieder. `FileList` kümmert sich nur noch um Listing, Reihenfolge, Sortierung,
Auswahl und Scroll-Position, also um den Kern. Kein geändertes Verhalten.

## Neu: `annotations::Stashed`

Gehört in den Zustand von Annotations, neben `Annotations`:

```rust
/// What a folder in the cache keeps of the annotations; the rest is made again from the items.
pub(in crate::list) struct Stashed {
    /// A compare view's result and checksums (the loader finds the same result again on the re-read).
    compared: ComparedView,
    /// A tag or compare view's real paths by item index, kept with the listing they belong to.
    tagged: ItemVec<LocalPath>,
}

impl Stashed {
    /// Heap bytes it keeps (for the memory budget).
    pub(in crate::list) fn heap_bytes(&self) -> usize {
        let paths = self.tagged.capacity() * size_of::<PathBuf>();
        paths + self.tagged.iter().map(|p| p.as_os_str().len()).sum::<usize>()
    }
}

impl Annotations {
    /// The folder goes into the cache: what is worth keeping goes with it.
    pub(in crate::list) fn stash(&mut self) -> Stashed {
        Stashed { compared: self.compared.take(), tagged: self.virtual_items.take_paths() }
    }

    /// A cached folder is shown again.
    pub(in crate::list) fn restore(&mut self, stashed: Stashed) {
        self.compared = stashed.compared;
        self.virtual_items.set_paths(stashed.tagged);
    }
}
```

## Snapshot

Vorher (browsing/state):

```rust
pub(super) struct Snapshot {
    pub(super) folder: PathBuf,
    pub(super) listing: Arc<Listing>,
    pub(super) order: Vec<ItemIx>,
    pub(super) sort: SortOrder,
    pub(super) folders: FolderPlacement,
    pub(super) sel: Selection,
    pub(super) scroll: V2,
    pub(super) disk: Option<DiskSpace>,
    pub(super) compared: ComparedView,
    pub(super) tagged: ItemVec<LocalPath>,
    pub(super) stashed: Instant,
}

impl Snapshot {
    fn heap_bytes(&self) -> usize {
        let paths = self.tagged.capacity() * size_of::<PathBuf>();
        let paths = paths + self.tagged.iter().map(|p| p.as_os_str().len()).sum::<usize>();
        self.listing.heap_bytes() + self.order.capacity() * size_of::<u32>() + paths
    }
}
```

Nachher:

```rust
/// What the list itself puts into the cache and sets again: the folder, its items and how they were shown.
pub(super) struct CoreStash {
    pub(super) folder: PathBuf,
    pub(super) listing: Arc<Listing>,
    pub(super) order: Vec<ItemIx>,
    pub(super) sort: SortOrder,
    pub(super) folders: FolderPlacement,
    pub(super) sel: Selection,
    pub(super) scroll: V2,
}

pub(super) struct Snapshot {
    pub(super) core: CoreStash,
    /// The annotations' part (compare result, real paths).
    pub(super) annotations: Stashed,
    /// Browsing's own part, filled by `keep`.
    disk: Option<DiskSpace>,
    stashed: Instant,
}

impl Snapshot {
    fn heap_bytes(&self) -> usize {
        let core = self.core.listing.heap_bytes() + self.core.order.capacity() * size_of::<u32>();
        core + self.annotations.heap_bytes()
    }
}
```

`disk` und `stashed` setzt Browsing selbst. Dafür nimmt `keep` die Teile des Kerns und der Annotations entgegen,
und `take_cached` stellt den Speicherplatz gleich wieder her:

```rust
impl Browsing {
    /// Keeps a folder that was shown (the oldest goes beyond the limit), with the drive's free space as known now.
    pub(super) fn keep(&mut self, core: CoreStash, annotations: Stashed) {
        if self.cache.len() == CACHED_FOLDERS {
            self.cache.pop_front();
        }
        let snapshot = Snapshot { core, annotations, disk: self.disk, stashed: Instant::now() };
        self.cache.push_back(snapshot);
    }

    /// Takes `folder` out of the cache, the newest if it is there twice; its free space is shown again.
    pub(super) fn take_cached(&mut self, folder: &Path, case: PathCase) -> Option<Snapshot> {
        let at = self.cache.iter().rposition(|s| case.same_path(&s.core.folder, folder))?;
        let snapshot = self.cache.remove(at)?;
        self.disk = snapshot.disk;
        Some(snapshot)
    }
}
```

`CoreStash` fasst die Felder des Kerns zusammen (`folder`, `listing`, `order`, `sort`, `folders`, `sel`, `scroll`):
das, was `FileList` selbst ablegt und wieder einsetzt.

## `stash`

Vorher (browsing/nav):

```rust
pub(in crate::list) fn stash(&mut self) {
    let b = &self.browsing;
    if self.core.folder().as_os_str().is_empty() || b.is_reading() || b.error().is_some() {
        return;
    }
    let listing = self.take_listing();
    let compared = self.annotations.compared_mut().take();
    let snapshot = Snapshot {
        folder: self.core.take_folder(),
        listing,
        order: std::mem::take(self.core.shown_mut().order_mut()),
        sort: self.core.shown().sort(),
        folders: self.core.shown().folders(),
        sel: std::mem::take(self.core.sel_mut()),
        scroll: self.core.viewport().scroll().offset,
        disk: self.browsing.disk(),
        compared,
        tagged: self.annotations.virtual_items_mut().take_paths(),
        stashed: std::time::Instant::now(),
    };
    self.browsing.keep(snapshot);
    self.core.shown_mut().view_mut().clear();
    self.core.content_mut().reset_names();
}
```

Nachher:

```rust
pub(in crate::list) fn stash(&mut self) {
    let b = &self.browsing;
    if self.core.folder().as_os_str().is_empty() || b.is_reading() || b.error().is_some() {
        return;
    }
    let core = CoreStash {
        listing: self.take_listing(),
        folder: self.core.take_folder(),
        order: std::mem::take(self.core.shown_mut().order_mut()),
        sort: self.core.shown().sort(),
        folders: self.core.shown().folders(),
        sel: std::mem::take(self.core.sel_mut()),
        scroll: self.core.viewport().scroll().offset,
    };
    self.browsing.keep(core, self.annotations.stash());
    self.core.shown_mut().view_mut().clear();
    self.core.content_mut().reset_names();
}
```

## Zurückholen in `show_folder`

Vorher:

```rust
if let Some(snapshot) = self.browsing.take_cached(&folder, case) {
    self.core.set_folder(crate::archive::place(snapshot.folder));
    self.load_look(views, cx);
    self.set_listing(snapshot.listing);
    self.core.content_mut().reset_names();
    *self.core.shown_mut().order_mut() = snapshot.order;
    *self.core.sel_mut() = snapshot.sel;
    self.browsing.set_disk(snapshot.disk);
    *self.annotations.compared_mut() = snapshot.compared;
    self.annotations.virtual_items_mut().set_paths(snapshot.tagged);
    self.core.viewport_mut().scroll_mut().reset_to = Some(snapshot.scroll);
    if snapshot.sort != self.core.shown().sort() || snapshot.folders != self.core.shown().folders() {
        self.resort();
    } else {
        self.rebuild_view();
    }
    // ...
}
```

Nachher:

```rust
if let Some(Snapshot { core, annotations, .. }) = self.browsing.take_cached(&folder, case) {
    self.core.set_folder(crate::archive::place(core.folder));
    self.load_look(views, cx);
    self.set_listing(core.listing);
    self.core.content_mut().reset_names();
    *self.core.shown_mut().order_mut() = core.order;
    *self.core.sel_mut() = core.sel;
    self.annotations.restore(annotations);
    self.core.viewport_mut().scroll_mut().reset_to = Some(core.scroll);
    if core.sort != self.core.shown().sort() || core.folders != self.core.shown().folders() {
        self.resort();
    } else {
        self.rebuild_view();
    }
    // ...
}
```

`self.annotations.restore` steht, wo heute die beiden Zuweisungen stehen: vor `rebuild_view`, das die Gruppen
nach Tags baut und dafür die echten Pfade braucht.

## `FolderLeft` in Annotations

Vorher:

```rust
Lifecycle::FolderLeft => {
    // Not stashed (still loading, an error): the result and the paths go now.
    drop(self.compared.take());
    drop(self.virtual_items.take_paths());
    self.places.leave();
}
```

Nachher:

```rust
Lifecycle::FolderLeft => {
    // Not stashed (still loading, an error): what the cache would have kept goes now.
    drop(self.stash());
    self.places.leave();
}
```

Damit ist die Reihenfolge-Falle aus Step 2 an einer Stelle beschrieben: Was `stash` nicht mitgenommen hat, wirft
`FolderLeft` weg. Dasselbe Paar `stash`/`restore` legt fest, was zum Cache gehört.

## Danach

- `Browsing::set_disk` bleibt nur für `Async::Disk` und für einen nicht gecachten Ordner (`set_disk(None)`).
- `stash` und der Cache-Zweig in `show_folder` brauchen `compared_mut` und `virtual_items_mut` nicht mehr. Die
  Accessoren bleiben, weil das Lesen (`Msg::Complete`, `Msg::Paths`, `Msg::Compared`) und die Checksummen sie noch
  benutzen. Das ist ein eigener Schritt: die Nachrichten des Loaders an die Teile verteilen.
- `use crate::list::annotations::ComparedView` fällt in browsing/state weg, dafür `annotations::Stashed`.

## Übersicht

| Teil | legt ab | holt zurück |
|---|---|---|
| FileList (Kern) | `CoreStash`: Ordner, Listing, Reihenfolge, Sortierung, Auswahl, Scroll | setzt sie ein, sortiert oder baut neu |
| Annotations | `Stashed`: Compare-Ergebnis, echte Pfade | `restore` |
| Browsing | `disk`, Zeitpunkt (in `keep`) | `disk` (in `take_cached`) |

## Commits und Prüfung

Ein Commit: `Stashed`, `CoreStash`, `keep`/`take_cached`, `stash`, Cache-Zweig in `show_folder`, `FolderLeft`.

`cargo fmt` und `cargo clippy --workspace` ohne Warnungen. Unit-Test für `Stashed::heap_bytes` und für
`Browsing::keep`/`take_cached` (Speicherplatz kommt zurück, ältester Ordner fällt über acht heraus), soweit sich
`Browsing` ohne GPUI erzeugen lässt. Keine Datei über 600 Zeilen.

Manuell:

- Ordner wechseln, dann Zurück und Vor: Auswahl, Scroll-Position und freier Speicher in der Statusleiste kommen
  sofort wieder
- Compare-Ansicht mit berechneten Prüfsummen verlassen und mit Zurück öffnen: Ergebnis und Prüfsummen sind da
- Virtuellen Tag-Ordner verlassen und mit Zurück öffnen: Gruppen und Pfade stimmen
- Ordner verlassen, während er noch lädt: kein Cache-Eintrag, nichts vom alten Ordner im neuen
- Viele Ordner nacheinander öffnen: der Speicher hinter den gecachten Ordnern wird weiter vom Budget freigegeben

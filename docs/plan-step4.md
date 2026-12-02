# Plan Step 4: die restlichen Schritte

Vierter und letzter Plan beim Zerlegen von `FileList` (Review-Punkt 3). Status: **noch nicht freigegeben**.

Erledigt sind Effects (Step 1), Lifecycle (Step 2) und der Ordner-Cache (Step 3). Offen sind vier Teilschritte, jeder
ein eigener Commit, jeweils ohne geändertes Verhalten:

| Teil | Thema | Wirkung auf den Review-Punkt |
|---|---|---|
| 4a | Shaping: `rebuild_view` als reine, getestete Funktion | `mod.rs` liest die Eingaben, statt die Stufen selbst zu fahren |
| 4b | Nachrichten an die Teile, denen sie gehören | `compared_mut`, `virtual_items_mut`, `places_mut` aus read/receive weg |
| 4c | `prepare()` von `paint()` trennen | `canvas.rs` ändert beim Malen keinen Zustand der Teile mehr |
| 4d | `items_pinned()` und `stamp()` pro Teil | `budget.rs` greift nicht mehr auf `finding`/`rename` zu, `stamp.rs` zählt keine Felder mehr auf |

Reihenfolge: 4a zuerst, weil es das größte Risiko hat (die Reihenfolge der Stufen entscheidet, was die Auswahl
behält) und Tests als Sicherheitsnetz bekommt. 4b bis 4d sind voneinander unabhängig.

---

## 4a Shaping

### Ziel

`rebuild_view` holt heute die Eingaben aus vier Teilen und fährt die Stufen der Reihe nach selbst: sichtbare Items und
Filter (`shown_order`), Compare-Chips (`compare_mut().filter`), Tag-Chip (`apply_tag_filter`), Gruppen
(`apply_groups`), Auswahl kürzen. Danach geben die Teile ihre Eingaben ab, und eine reine Funktion `shape()` ohne
GPUI-Typen baut die Reihenfolge. Die Gruppen bleiben eine eigene Stufe danach, weil `Grouping` dabei seine Zeilen
schreibt.

### Neu: Modul `list::shaping`

```rust
//! Building the shown items from the sorted order: hidden items, the filter (with the subfolders a view keeps),
//! the compare chips and the tag chip, in this order. No GPUI; the parts hand over what each stage needs.

/// What the stages after the sort need, handed over by the parts that own it.
pub(in crate::list) struct ShapeInputs<'a> {
    pub(in crate::list) show_hidden: bool,
    pub(in crate::list) filter: Option<Filter>,
    /// Subfolders kept while filtering (a view's matches below them); empty without a filter.
    pub(in crate::list) deep: HashSet<String>,
    /// The compare chips with valid marks; `None` while they hide nothing.
    pub(in crate::list) compare: Option<CompareStage<'a>>,
    /// The tag chip; `None` without one.
    pub(in crate::list) tag: Option<TagStage<'a>>,
}

pub(in crate::list) struct CompareStage<'a> {
    pub(in crate::list) show: CompareShow,
    pub(in crate::list) marks: &'a ItemVec<CompareMark>,
}

pub(in crate::list) struct TagStage<'a> {
    /// The chip's bit; 0 for a tag beyond the shown ones (nothing stays, as today).
    pub(in crate::list) bit: TagMask,
    pub(in crate::list) masks: &'a TagMasks,
    pub(in crate::list) stamp: IndexStamp,
}

/// Builds `view` from the sorted `order`. Returns the compare totals before the chips hid items.
pub(in crate::list) fn shape(
    listing: &Listing,
    order: &[ItemIx],
    i: &ShapeInputs<'_>,
    view: &mut Vec<ItemIx>,
) -> Option<CompareCounts> {
    view.clear();
    let kept = |ix: ItemIx| !i.deep.is_empty() && listing[ix].is_dir() && i.deep.contains(listing.name(ix));
    filemar_fs::listing::shown_order(listing, order, i.show_hidden, i.filter.as_ref(), kept, view);
    let counts = i.compare.as_ref().map(|c| {
        let counts = compare::counts(c.marks, view);
        view.retain(|&ix| c.show.keeps(c.marks.get(ix).copied()));
        counts
    });
    if let Some(t) = &i.tag {
        view.retain(|&ix| t.bit != 0 && t.masks.mask_of(ix, t.stamp) & t.bit != 0);
    }
    counts
}
```

Die Teile liefern ihre Stufe:

```rust
impl CompareMarks {
    /// The chips' stage while they hide something and the marks are valid for `now`.
    pub(in crate::list) fn stage(&self, now: IndexStamp) -> Option<CompareStage<'_>> {
        let marks = self.valid(now).filter(|_| self.show.is_active())?;
        Some(CompareStage { show: self.show, marks })
    }

    /// The totals `shape` counted before the chips hid items.
    pub(in crate::list) fn set_filtered(&mut self, counts: Option<CompareCounts>) {
        self.filtered = counts;
    }
}

impl Annotations {
    /// The tag chip's stage for the chip `tag`.
    pub(in crate::list) fn tag_stage(&self, tag: Option<&str>, stamp: IndexStamp) -> Option<TagStage<'_>> {
        let bit = match self.tags.position(tag?) {
            Some(pos) if pos < filemar_core::tags::MAX_SHOWN => 1u64 << pos,
            _ => 0,
        };
        Some(TagStage { bit, masks: &self.tags, stamp })
    }
}
```

`CompareShow::keeps` wird `pub(in crate::list)`.

### `rebuild_view`

Vorher (mod.rs):

```rust
pub(super) fn rebuild_view(&mut self) {
    let mut view = std::mem::take(self.core.shown_mut().view_mut());
    view.clear();
    let filter = self.compiled_filter();
    let deep = if filter.is_some() { self.finding.kept_while_filtering(self.core.mode()) } else { HashSet::new() };
    let (listing, show_hidden) =
        (self.core.listing(), self.core.shown().show_hidden() || self.saved_shows_hidden());
    let kept = |i: ItemIx| !deep.is_empty() && listing[i].is_dir() && deep.contains(listing.name(i));
    filemar_fs::listing::shown_order(listing, self.core.shown().order(), show_hidden, filter.as_ref(), kept, &mut view);
    *self.core.shown_mut().view_mut() = view;
    let now = self.core.content().index_stamp();
    self.annotations.compare_mut().filter(now, self.core.shown_mut());
    self.apply_tag_filter();
    self.apply_groups();
    let p = self.core.parts();
    let (view, sel) = (p.shown.view(), p.sel);
    sel.keep_only(view);
}
```

Nachher:

```rust
pub(super) fn rebuild_view(&mut self) {
    let mut view = std::mem::take(self.core.shown_mut().view_mut());
    let filter = self.compiled_filter();
    let now = self.core.content().index_stamp();
    let inputs = ShapeInputs {
        show_hidden: self.core.shown().show_hidden() || self.saved_shows_hidden(),
        deep: if filter.is_some() { self.finding.kept_while_filtering(self.core.mode()) } else { HashSet::new() },
        filter,
        compare: self.annotations.compare().stage(now),
        tag: self.annotations.tag_stage(self.finding.find().quick().tag.as_deref(), now),
    };
    let counts = shaping::shape(self.core.listing(), self.core.shown().order(), &inputs, &mut view);
    drop(inputs);
    *self.core.shown_mut().view_mut() = view;
    self.annotations.compare_mut().set_filtered(counts);
    // Groups after the chips: `Grouping` writes its rows for exactly the items that stay.
    self.apply_groups();
    let p = self.core.parts();
    p.sel.keep_only(p.shown.view());
}
```

Danach fallen `CompareMarks::filter` und `FileList::apply_tag_filter` weg.

### Tests (`shaping::tests`)

`shape()` braucht kein GPUI. Ein `Listing` aus wenigen Items, dazu `TagMasks` über einen `#[cfg(test)]`-Konstruktor:

- versteckte Items fallen ohne `show_hidden` heraus, mit bleiben sie
- der Filter behält passende Items und die Unterordner aus `deep`
- Compare-Chips: die Zählung kommt *vor* dem Ausblenden (Chips zeigen auch, was sie verstecken)
- Items ohne Mark bleiben bei aktiven Chips
- Tag-Chip mit Bit 0 lässt nichts übrig, mit gültigem Bit nur die markierten Items
- Reihenfolge der Stufen: ein Item, das der Filter entfernt, zählt nicht in den Compare-Summen

---

## 4b Nachrichten an ihre Besitzer

### Ziel

Zwei Stellen verteilen heute Nachrichten von Hand in die Teile: `receive_listing` (Loader) und `receive_async`
(Worker). Danach gehen die Nachrichten, die nur einen Teil betreffen, an diesen Teil. Was das Listing ändert oder
`cx`/Settings braucht (Ordnergrößen, Tags, verschwundene Suchtreffer, Watcher-Änderungen, Navigation, Umbenennen,
Anlegen), bleibt bei `FileList` – das ist echte Koordination.

### Loader: `annotations::ReadNote`

Die Nachrichten, die vor dem Listing kommen und bei einem Re-Read darauf warten, werden ein Typ:

```rust
/// What a read tells the annotations about its items, sent before the listing (a re-read holds it until then).
pub(crate) enum ReadNote {
    Trash(ItemVec<TrashEntry>),
    Tagged(ItemVec<LocalPath>),
    Compared(SharedResult, Arc<Shown>),
}

impl Annotations {
    /// Takes what the read said about its items, once they are the ones shown.
    pub(in crate::list) fn take_note(&mut self, note: ReadNote) {
        match note {
            ReadNote::Trash(entries) => self.virtual_items.set_trash(entries),
            ReadNote::Tagged(paths) => self.virtual_items.set_paths(paths),
            ReadNote::Compared(result, shown) => self.compared.set(result, shown),
        }
    }
}
```

`Msg::Trash`, `Msg::Tagged` und `Msg::Compared` werden `Msg::Note(ReadNote)`. Der Loader hält statt drei Feldern
(`held_paths`, `held_trash`, `held_compared`) eine Liste `held: Vec<ReadNote>` mit `hold(note)` und
`take_held() -> Vec<ReadNote>`.

Vorher (browsing/read):

```rust
Msg::Complete { listing, order, sort, folders } => {
    let old = self.set_listing(std::sync::Arc::new(listing));
    if let Some(paths) = self.browsing.loader_mut().and_then(Loader::take_paths) {
        self.annotations.virtual_items_mut().set_paths(paths);
    }
    if let Some(entries) = self.browsing.loader_mut().and_then(Loader::take_trash) {
        self.annotations.virtual_items_mut().set_trash(entries);
    }
    if let Some((result, shown)) = self.browsing.loader_mut().and_then(Loader::take_compared) {
        self.annotations.compared_mut().set(result, shown);
    }
    // ...
}
Msg::Labels(labels) => self.annotations.places_mut().set_labels(labels),
Msg::Trash(entries) => match held(&mut self.browsing) {
    Some(loader) => loader.hold_trash(entries),
    None => self.annotations.virtual_items_mut().set_trash(entries),
},
Msg::Tagged(paths) => match held(&mut self.browsing) {
    Some(loader) => loader.hold_paths(paths),
    None => self.annotations.virtual_items_mut().set_paths(paths),
},
Msg::Compared(result, shown) => match held(&mut self.browsing) {
    Some(loader) => loader.hold_compared(result, shown),
    None => self.annotations.compared_mut().set(result, shown),
},
```

Nachher:

```rust
Msg::Complete { listing, order, sort, folders } => {
    let old = self.set_listing(std::sync::Arc::new(listing));
    for note in self.browsing.loader_mut().map(Loader::take_held).unwrap_or_default() {
        self.annotations.take_note(note);
    }
    // ...
}
Msg::Labels(labels) => self.annotations.set_labels(labels),
// A re-read keeps the old items on screen until its listing comes: what belongs to the new items waits for it.
Msg::Note(note) => match held(&mut self.browsing) {
    Some(loader) => loader.hold(note),
    None => self.annotations.take_note(note),
},
```

### Worker: `Async`

Vorher (receive):

```rust
Async::Error(e) => self.browsing.set_message(e, true),
Async::Disk(folder, space) if folder == self.core.folder() => self.browsing.set_disk(space),
Async::Disk(..) => {}
Async::Media(key, read) => {
    let now = self.core.content().index_stamp();
    self.annotations.facts_mut().set_media(key, now, self.core.listing(), read);
}
Async::Checksum(run, i, value) => self.annotations.compared_mut().set_checksum(run, i, value),
```

Nachher:

```rust
/// Results for Browsing alone.
pub(in crate::list) enum BrowsingMsg { Error(String), Disk(PathBuf, Option<DiskSpace>) }
/// Results for the annotations alone.
pub(in crate::list) enum AnnotationMsg { Media(IndexStamp, Vec<(ItemIx, MediaInfo)>), Checksum(u64, usize, String) }

// receive_async:
Async::Browsing(m) => self.browsing.receive(m, self.core.folder()),
Async::Annotations(m) => self.annotations.receive(m, self.core.content()),
```

```rust
impl Browsing {
    pub(in crate::list) fn receive(&mut self, msg: BrowsingMsg, shown: &Path) {
        match msg {
            BrowsingMsg::Error(e) => self.set_message(e, true),
            BrowsingMsg::Disk(folder, space) if folder == shown => self.disk = space,
            BrowsingMsg::Disk(..) => {}
        }
    }
}

impl Annotations {
    pub(in crate::list) fn receive(&mut self, msg: AnnotationMsg, content: &Content) {
        match msg {
            AnnotationMsg::Media(key, read) => self.facts.set_media(key, content.index_stamp(), content.listing(), read),
            AnnotationMsg::Checksum(run, i, value) => self.compared.set_checksum(run, i, value),
        }
    }
}
```

Die Sender (`sender()` in Medien-, Prüfsummen- und Speicherplatz-Workern) packen ihre Ergebnisse entsprechend ein.

### Danach

- `virtual_items_mut` hat keine Aufrufer mehr und wird gelöscht. `compared_mut` bleibt für das Starten und Stoppen
  der Prüfsummen (`compare_view`). `places_mut` bleibt nur bis 4c (`is_cloud` in `canvas`); `annotations::sync`
  nimmt dann das Feld direkt.
- Die 11 Stellen, die heute `Async::Error`, `Async::Disk`, `Async::Media` oder `Async::Checksum` senden, packen ihr
  Ergebnis in `Async::Browsing(..)` bzw. `Async::Annotations(..)`.
- `Browsing::set_disk` bleibt nur für `set_disk(None)` bei einem nicht gecachten Ordner.

---

## 4c `prepare()` und `paint()` trennen

### Ziel

`paint()` bringt heute Teile auf Stand und malt in einem. Auch tief in `paint_classic` ändert sich noch Zustand:
`grouping.sync_types` (Gruppen nach Dateityp, sobald Icon-Namen kommen) und `places_mut().is_cloud` (merkt sich
das Ergebnis). Danach sammelt `prepare()` alles, was Zustand ändert, und das Malen liest die Teile nur noch. Ausnahme
bleiben Viewport, Pointer und die View-Zustände im Kern, die das Malen selbst führt.

Vorher (canvas):

```rust
pub(super) fn paint(&mut self, views, bounds, hitbox, window, cx) {
    self.browsing.mark_shown();
    self.reload_if_stale(cx);
    let shared = Shared::get(cx);
    // ... SyncInputs ...
    let fx = self.annotations.sync(&inputs) | self.grouping.follow_mode(self.core.mode());
    self.reshape(fx);
    self.leave_views(views, window, cx);
    self.rename.drop_if_lost(self.core.shown().view());
    self.paint_view(views, bounds, hitbox, window, cx);
    // ...
}

// paint_classic, details:
cloud = self.annotations.places_mut().is_cloud(self.core.folder());
// ...
if self.grouping.types_stale(stamp, exts, cx.global::<Icons>().names_received()) {
    let listing = self.core.listing();
    let fx = cx.update_global::<Icons, _>(|icons, _| self.grouping.sync_types(listing, stamp, icons));
    self.reshape(fx);
}
```

Nachher:

```rust
/// Brings the parts up to date for the next frame: the only place a paint changes their state.
fn prepare(&mut self, cx: &mut Context<Self>) {
    self.browsing.mark_shown();
    self.reload_if_stale(cx);
    let shared = Shared::get(cx);
    // ... SyncInputs as today ...
    let fx = self.annotations.sync(&inputs)
        | self.grouping.follow_mode(self.core.mode())
        | self.sync_group_types(cx);
    self.reshape(fx);
    // A rename whose item is no longer shown ends.
    self.rename.drop_if_lost(self.core.shown().view());
}

pub(super) fn paint(&mut self, views, bounds, hitbox, window, cx) {
    self.prepare(cx);
    self.leave_views(views, window, cx);
    self.paint_view(views, bounds, hitbox, window, cx);
    // ...
}

/// Groups by type once the icon names came (details only).
fn sync_group_types(&mut self, cx: &mut Context<Self>) -> Effects {
    if self.core.mode() != ModeId::DETAILS { return Effects::NONE; }
    Icons::ensure(cx);
    let (stamp, exts) = (self.core.content().index_stamp(), self.core.listing().extensions().len());
    if !self.grouping.types_stale(stamp, exts, cx.global::<Icons>().names_received()) { return Effects::NONE; }
    let listing = self.core.listing();
    cx.update_global::<Icons, _>(|icons, _| self.grouping.sync_types(listing, stamp, icons))
}
```

`PlaceItems::is_cloud` teilt sich in `sync_cloud(&mut self, folder)` (rechnet neu, wenn sich die Version des
Netzwerk-Monitors geändert hat; aufgerufen in `annotations.sync`) und `is_cloud(&self) -> bool` (liest nur).

`rename.drop_if_lost` wandert vor `leave_views`. Beide berühren getrennte Zustände (Umbenennen und View-Zustände),
die Reihenfolge ist egal.

---

## 4d `items_pinned()` und `stamp()` pro Teil

### Ziel

`budget.rs` fragt heute `finding.in_search()` und `rename.is_open()` selbst, `stamp.rs` zählt 20 Felder aus sechs
Teilen auf. Danach antwortet jeder Teil selbst.

### Speicherbudget

Vorher (browsing/budget):

```rust
if self.browsing.is_reading()
    || self.finding.in_search()
    || self.rename.is_open()
    || self.core.listing().is_empty()
{
    return false;
}
```

Nachher:

```rust
if self.items_pinned() || self.core.listing().is_empty() {
    return false;
}
```

```rust
// lifecycle (neben `lifecycle()`: dieselben Teile, gefragt statt benachrichtigt)
impl FileList {
    /// A part still needs the items: they may not be unloaded.
    pub(in crate::list) fn items_pinned(&self) -> bool {
        self.browsing.pins_items() || self.finding.pins_items() || self.rename.pins_items()
    }
}

impl Browsing    { fn pins_items(&self) -> bool { self.is_reading() } }   // the read writes into them
impl Finding     { fn pins_items(&self) -> bool { self.in_search() } }    // search hits cannot be read again
impl RenameEditor { fn pins_items(&self) -> bool { self.is_open() } }     // the field names an item
```

### Chrome-Stamp

Vorher (stamp):

```rust
let b = &self.browsing;
(self.is_loading(), b.is_reloading(), b.is_stale(), self.rename.is_open(), self.core.shown().show_hidden())
    .hash(&mut h);
(self.core.mode(), self.classic_look().zoom, self.core.shown().sort(), self.grouping.by(), b.error(), b.message())
    .hash(&mut h);
b.disk().map(|d| (d.total, d.free)).hash(&mut h);
self.finding.find().stamp().hash(&mut h);
self.finding.results().map(super::finding::Results::stamp).hash(&mut h);
// ...
```

Nachher:

```rust
(self.core.content().index_stamp(), self.core.shown().version(), self.core.shown().view().len(),
 self.core.sel().version(), self.core.deep().version, self.core.shown().show_hidden(),
 self.core.mode(), self.core.shown().sort(), self.is_loading(), self.classic_look().zoom)
    .hash(&mut h);
self.browsing.stamp(&mut h);
self.annotations.stamp(&mut h);
self.finding.stamp(&mut h);
self.grouping.stamp(&mut h);
self.rename.stamp(&mut h);
self.folder_view_state().hash(&mut h);
self.read_view(views, |v, vcx| v.hash_status(vcx, &mut h));
self.view_filter_matches(views).hash(&mut h);
```

Jeder Teil hat `fn stamp(&self, h: &mut impl Hasher)` mit dem Doc-Kommentar "what the window's bars read of it":

| Teil | hasht |
|---|---|
| Browsing | `is_reloading`, `is_stale`, `error`, `message`, `disk` (total, free) |
| Annotations | `compare().version()` |
| Finding | `find().stamp()`, `results().map(Results::stamp)` (die heutigen `stamp()` werden privat) |
| Grouping | `by()` |
| RenameEditor | `is_open()` |

`is_loading()` und die Zoom-Stufe bleiben bei `FileList`, weil sie mehrere Teile zusammen lesen.

---

## Commits und Prüfung

| Commit | Inhalt |
|---|---|
| 4a | `shaping` mit Tests, `CompareMarks::stage`/`set_filtered`, `Annotations::tag_stage`, `rebuild_view` umgestellt, `CompareMarks::filter` und `apply_tag_filter` gelöscht |
| 4b | `ReadNote` und `Loader::hold`/`take_held`; `BrowsingMsg`/`AnnotationMsg` mit `receive`; ungenutzte Accessoren gelöscht |
| 4c | `prepare()`, `sync_group_types`, `PlaceItems::sync_cloud`/`is_cloud(&self)` |
| 4d | `items_pinned()`/`pins_items()`, `stamp()` pro Teil |

Jeder Commit mit `cargo fmt` und `cargo clippy --workspace --all-targets` ohne Warnungen und `cargo test -p filemar`.
Unit-Tests: `shaping` (siehe oben), `Loader::hold`/`take_held` (Reihenfolge bleibt, leer nach dem Nehmen),
`pins_items` von `Finding` und `RenameEditor`, `Browsing::stamp` ändert sich mit dem Speicherplatz. Keine Datei über
600 Zeilen.

Manuell:

- 4a: Filter tippen (auch in der Landschaft mit Treffern in Unterordnern), versteckte Dateien ein/aus, Compare-Chips
  mit Summen in der Statusleiste, Tag-Chip, Gruppieren nach Tags und Duplikaten, Auswahl bleibt nur auf sichtbaren
  Items
- 4b: Refresh in einer Compare-Ansicht und im Papierkorb (alte Daten bleiben bis zum neuen Listing), virtueller
  Tag-Ordner, Laufwerksnamen in "Dieser PC", Medieninfos in den Details, Prüfsummen, freier Speicher in der
  Statusleiste
- 4c: Gruppieren nach Typ in einem neuen Ordner (Gruppen kommen, sobald Icons da sind), Cloud-Spalte in einem
  OneDrive/Nextcloud-Ordner, F2 und dann das Item wegfiltern
- 4d: Hintergrund-Tab über 32 MB mit laufender Suche bzw. offenem F2 wird nicht entladen, ohne beides schon; Titel-,
  Status- und Befehlsleiste folgen Laden, Fehler, Meldung, Speicherplatz, Gruppierung, Suche und Umbenennen

## Danach

Von der Ziel-Tabelle der Übersicht bleiben Zugriffe auf mehrere Teile dort, wo `FileList` wirklich koordiniert:
Navigation (`show_folder`), Lesen des Ordners (`receive_listing`) und die Worker-Ergebnisse, die das Listing ändern.
Die Zahl der Methoden auf `FileList` sinkt dabei nur wenig; der Gewinn liegt darin, dass Zustand und Regeln der Teile
bei den Teilen liegen. Danach den Review-Punkt neu messen (Felder pro Datei wie in der Übersicht) und abschließen.

# Plan: `Shared` aufteilen

Plan für Review-Punkt 2 (God Object `Shared`). Status: **umgesetzt** (2a–2g).

## Ausgangslage

`Shared` (`crate::shared`) ist ein GPUI-Global, das zwölf verschiedene Dinge hält:

| Feld | Verantwortung | Wer es braucht |
|---|---|---|
| `settings`, `settings_saver`, `settings_save_pending`, `settings_version` | Einstellungen lesen, ändern, verzögert speichern, Versionszähler | fast alle (103× `.settings()`, 27× `change_settings`, 11× `change_settings_if`, 38× `update_settings`) |
| `session`, `session_saver`, `found.separate` | Session (geschlossene Fenster, zuletzt besuchte Ordner, Tab-Sessions) | Fenster, Tabs, Exit (7× `.session()`, 17× `change_session`) |
| `found.locations`, `found.shells`, `found.system_language`, `found.config_dir` | Was der Prozess beim Start gefunden hat | Sidebar, Places, Terminal, Backup, Exit |
| `places` (`RefCell<PlacesCache>`) | Cache: welche Pfade eigene Icons haben | Liste, Sidebar |
| `found.update` | Update-Prüfung und Download | Toolbar, Einstellungen (10×) |
| `found.network` | Netzlaufwerke, Erreichbarkeit | Liste, Dialoge, Sync (≈ 8×) |
| `found.tag_index` | Tag-Index-Thread | Tags (1×), Exit |
| `store_notices` | Karten „Datei konnte nicht gelesen werden“ | Fenster (4×) |

Zahlen von heute: **220** Aufrufe von `Shared::get(cx)` in **107** Dateien, davon 31 als `let shared = Shared::get(cx);`, die
mehrere Teile lesen.

Was dabei stört:

1. **Service Locator.** Wer nur die Einstellungen lesen will, bekommt Updater, Netzwerk-Monitor und Tag-Index mit.
   An der Signatur einer Funktion sieht man nicht, was sie braucht.
2. **Konstruktor mit Seiteneffekten.** `Shared::new` startet vier Threads (Locations, Shells, Netzwerk, Tag-Index,
   dazu die zwei Saver), setzt die Sprache prozessweit, registriert die Plattform bei den Commands und konfiguriert den
   Remote-Hub. Was beim Start in welcher Reihenfolge passiert, steht verstreut in `main` und `Shared::new`.
3. **Fest verdrahtete Folgen einer Einstellungsänderung.** `apply_settings` kennt Sprache, Keymap, Netzwerk und
   Updater. Jede neue Folge ist eine Änderung an `Shared`.
4. **Grobe Lease.** `cx.update_global::<Shared, _>` verleiht den ganzen Zustand. Wer darin (auch indirekt) ein
   anderes Stück von `Shared` liest, löst eine Panic aus. Je mehr drin steckt, desto größer die Fläche.

## Ziel

`Shared` verschwindet. An seine Stelle treten kleine Globals, jedes mit einer Verantwortung und einem eigenen
`get(cx)`; der Start steht an einer Stelle und in sichtbarer Reihenfolge.

| Neu | Inhalt | Ersetzt |
|---|---|---|
| `app_state::SettingsStore` | Settings, Saver, Version, Liste der **Follower** | `settings*`, `apply_settings`, `change_settings*`, `update_settings` |
| `app_state::SessionStore` | Session, Saver, `separate` | `session*`, `change_session`, `save_session`, `visited`, `separate()` |
| `app_state::Discovery` | Locations, Shells, Systemsprache, Config-Ordner, Places-Cache | `found.locations/shells/system_language/config_dir`, `places`, `current_volumes`, `shell_list` |
| `app_state::StoreNotices` | Karten für nicht lesbare Dateien | `store_notices`, `show_store_notice`, `close_store_notice` |
| `update::Updater` (`impl Global`) | wie heute | `found.update` |
| `network::NetworkMonitor` (`impl Global`) | wie heute | `found.network` |
| `tag_index::TagIndexService` (`impl Global`) | wie heute | `found.tag_index`, `take_tag_index_report` |
| `app_state::startup` | `install()` und `finish()`: Stores anlegen, Dienste starten, Follower registrieren | `Shared::new`, `Shared::finish`, Teile von `main` |

Kein Verhalten ändert sich: dieselben Threads, dieselbe Reihenfolge, dieselben Dateien.

---

## 2a Dienste als eigene Globals

Updater, Netzwerk-Monitor und Tag-Index sind schon eigene Typen; sie hängen nur in `Found`. Jeder bekommt
`impl Global` und ein `get(cx)`.

```rust vorher crate::shared
pub(crate) fn update(&self) -> &crate::update::Updater {
    &self.found.update
}

pub(crate) fn network(&self) -> &crate::network::NetworkMonitor {
    &self.found.network
}

// Aufrufer
let net = Shared::get(cx).network().snapshot();
Shared::get(cx).update().check_now();
```

```rust nachher crate::network, crate::update
impl Global for NetworkMonitor {}

impl NetworkMonitor {
    pub(crate) fn get(cx: &App) -> &Self {
        cx.global::<Self>()
    }
}

// Aufrufer
let net = NetworkMonitor::get(cx).snapshot();
Updater::get(cx).check_now();
```

Der Tag-Index braucht `&mut` für `take_report` und `finish`; dafür `cx.update_global::<TagIndexService, _>`.
`watch_tag_index` zieht in `crate::tag_index`.

Aufrufer: ≈ 22 Stellen (10 Updater, ≈ 8 Netzwerk, Tag-Index, `main`, `exit`).

## 2b `StoreNotices`

```rust vorher crate::shared
pub(crate) struct Shared {
    // …
    store_notices: Vec<StoreNotice>,
}

pub(crate) fn show_store_notice(notice: StoreNotice, cx: &mut App) {
    cx.update_global::<Shared, _>(|s, _| {
        s.store_notices.retain(|n| n.store != notice.store);
        s.store_notices.push(notice);
    });
    cx.refresh_windows();
}
```

```rust nachher crate::app_state::notices
//! Cards for stored files (settings, session, tag index) that could not be read in full at the start: one per
//! file, in every window, until it is closed.

#[derive(Default)]
pub(crate) struct StoreNotices(Vec<StoreNotice>);

impl Global for StoreNotices {}

impl StoreNotices {
    pub(crate) fn get(cx: &App) -> &[StoreNotice] {
        &cx.global::<Self>().0
    }

    /// Shows `notice` in every window (instead of an earlier one of the same store).
    pub(crate) fn show(notice: StoreNotice, cx: &mut App) {
        cx.update_global::<Self, _>(|s, _| {
            s.0.retain(|n| n.store != notice.store);
            s.0.push(notice);
        });
        cx.refresh_windows();
    }

    pub(crate) fn close(store: Store, cx: &mut App) { /* … */ }
}
```

`Store`, `StoreNotice` und `StoreNotice::of` ziehen mit um. Aufrufer: 5 Stellen.

## 2c `Discovery`

Was der Prozess beim Start findet. Die Hintergrund-Threads startet `Discovery::start`, eine Funktion, die
ausdrücklich „start“ heißt, kein `new`.

```rust vorher crate::shared
struct Found {
    locations: Arc<OnceLock<Vec<Location>>>,
    shells: Arc<OnceLock<Vec<ShellInfo>>>,
    separate: bool,
    system_language: String,
    config_dir: PathBuf,
    update: crate::update::Updater,
    network: crate::network::NetworkMonitor,
    tag_index: crate::tag_index::TagIndexService,
}

/// Braucht `self.settings` nur für die eigenen Shells.
pub(crate) fn shell_list(&self) -> Option<Vec<ShellInfo>> {
    let detected = self.found.shells.get()?;
    let style = PathStyle::native();
    Some(with_custom_shells(detected, &self.settings.custom_shells, style))
}
```

```rust nachher crate::app_state::discovery
//! What the process found at the start, some of it read in the background: the sidebar locations, the installed
//! shells, the OS UI language, the config folder, and the places built from the locations and the network.

pub(crate) struct Discovery {
    locations: Arc<OnceLock<Vec<Location>>>,
    shells: Arc<OnceLock<Vec<ShellInfo>>>,
    system_language: String,
    config_dir: PathBuf,
    places: RefCell<PlacesCache>,
}

impl Global for Discovery {}

impl Discovery {
    /// Starts reading the locations and the shells in the background.
    pub(crate) fn start(platform: &'static dyn Platform, config_dir: PathBuf) -> Self { /* … */ }

    pub(crate) fn get(cx: &App) -> &Self {
        cx.global::<Self>()
    }

    /// The shells to choose from: the installed ones and the user's own (`custom`).
    pub(crate) fn shell_list(&self, custom: &[CustomShell]) -> Option<Vec<ShellInfo>> { /* … */ }

    /// Places for the network check `net`; the cache is built again when either changed.
    pub(crate) fn places_for(&self, net: &NetSnapshot) -> (Arc<Places>, u64) { /* … */ }
}

/// Free function: needs the network monitor and the locations.
pub(crate) fn current_volumes(cx: &App) -> Arc<Vec<PathBuf>> { /* … */ }
```

`Discovery::places()` ohne Argument fällt weg: Die zwei Aufrufer holen sich den Snapshot über
`NetworkMonitor::get(cx)` und rufen `places_for`. So hängt `Discovery` nicht vom Netzwerk-Monitor ab.

Aufrufer: ≈ 16 Stellen (`config_dir` 7, `locations` 2, `places` 3, `shell_list`, `system_language`, `current_volumes`).

## 2d `SessionStore`

```rust vorher crate::shared
pub(crate) fn change_session<R>(cx: &mut App, f: impl FnOnce(&mut Session) -> R) -> R {
    cx.update_global::<Shared, _>(|s, _| f(&mut s.session))
}

pub(crate) fn separate(&mut self) {
    self.found.separate = true;
    self.session_saver.disable();
}

// Aufrufer
let recent = &Shared::get(cx).session().recent_folders;
Shared::change_session(cx, |s| s.closed.push(entry));
```

```rust nachher crate::app_state::session_store
//! The session (closed windows, recent folders, tab sessions) and its saving on a background thread. A process
//! that does not own the session (single instance off) neither restores nor writes it.

pub(crate) struct SessionStore {
    session: Session,
    saver: Saver<Session>,
    separate: bool,
}

impl Global for SessionStore {}

impl SessionStore {
    pub(crate) fn new(session: Session, config_dir: PathBuf, separate: bool) -> Self { /* … */ }
    pub(crate) fn read(cx: &App) -> &Session { &cx.global::<Self>().session }
    pub(crate) fn is_separate(cx: &App) -> bool { cx.global::<Self>().separate }
    pub(crate) fn change<R>(cx: &mut App, f: impl FnOnce(&mut Session) -> R) -> R { /* … */ }
    pub(crate) fn visited(folder: &Path, cx: &mut App) { /* … */ }
    pub(crate) fn save(cx: &mut App) { /* … */ }
    pub(crate) fn finish(cx: &mut App) { /* … */ }
}

// Aufrufer
let recent = &SessionStore::read(cx).recent_folders;
SessionStore::change(cx, |s| s.closed.push(entry));
```

`separate` wird beim Anlegen übergeben statt hinterher gesetzt (heute: `new`, dann `separate()`, dann
`set_global`). Aufrufer: ≈ 30 Stellen.

## 2e `SettingsStore` mit Followern

Der größte Schritt, fast nur mechanisch. Die Folgen einer Änderung kennt der Store nicht mehr selbst; der Start
registriert sie als Follower.

```rust vorher crate::shared
fn settings_changed(cx: &mut App) {
    let schedule = cx.update_global::<Shared, _>(|s, cx| {
        s.apply_settings(cx);
        !std::mem::replace(&mut s.settings_save_pending, true)
    });
    // … Timer, dann send_settings()
}

fn apply_settings(&mut self, cx: &mut App) {
    apply_global(&self.settings, &self.found.system_language);
    crate::commands::keymap::apply(&self.settings.shortcuts, cx);
    self.found.network.set_pair_folders(pair_folders(&self.settings));
    self.found.update.configure(&self.settings);
    self.settings_version += 1;
}
```

```rust nachher crate::app_state::settings_store
//! The settings every window reads, and their changes: each change runs the followers the start registered
//! (language, shortcuts, …) and bumps the version every window compares; the settings are written a moment
//! later on the saver thread, once for a burst of changes.

/// What follows from changed settings in the process. It gets the settings as an argument: the store is lent
/// out while it runs, so `SettingsStore::read` would panic there.
type Follower = Box<dyn Fn(&Settings, &mut App)>;

pub(crate) struct SettingsStore {
    settings: Settings,
    saver: Saver<Settings>,
    save_pending: bool,
    version: u64,
    followers: Vec<Follower>,
}

impl SettingsStore {
    pub(crate) fn read(cx: &App) -> &Settings { &cx.global::<Self>().settings }
    pub(crate) fn version(cx: &App) -> u64 { cx.global::<Self>().version }

    /// Runs `f` after every change, in the order of registration.
    pub(crate) fn follow(cx: &mut App, f: impl Fn(&Settings, &mut App) + 'static) {
        cx.global_mut::<Self>().followers.push(Box::new(f));
    }

    fn changed(cx: &mut App) {
        let schedule = cx.update_global::<Self, _>(|s, cx| {
            for f in &s.followers {
                f(&s.settings, cx);
            }
            s.version += 1;
            !std::mem::replace(&mut s.save_pending, true)
        });
        // … Timer, dann send() – unverändert
    }
}
```

Die Aufrufer ändern sich so:

```rust vorher Aufrufer (≈ 180 Stellen)
let hidden = Shared::get(cx).settings().show_hidden;
Shared::change_settings(cx, |s| s.show_hidden = !s.show_hidden);
crate::shared::update_settings(cx, |s| s.dates = dates);

let shared = Shared::get(cx);
let net = shared.network().snapshot();
let rsync = &shared.settings().cloud.rsync;
```

```rust nachher Aufrufer
let hidden = SettingsStore::read(cx).show_hidden;
SettingsStore::change(cx, |s| s.show_hidden = !s.show_hidden);
SettingsStore::update(cx, |s| s.dates = dates); // ändert und zeichnet alle Fenster neu

let net = NetworkMonitor::get(cx).snapshot();
let rsync = &SettingsStore::read(cx).cloud.rsync;
```

Die rund 150 Einzeiler gehen per `sed` (`Shared::get(cx).settings()` → `SettingsStore::read(cx)`,
`Shared::change_settings` → `SettingsStore::change`, …). Die 31 `let shared = …`-Stellen werden von Hand aufgelöst;
dabei wird sichtbar, welche Funktion wirklich mehrere Stores braucht.

`filemar_ui_base::theme::read_settings_with` bekommt `|cx| cx.try_global::<SettingsStore>().map(…)`.

## 2f Start und Ende an einer Stelle; `shared.rs` löschen

```rust vorher main + Shared::new
// main
cx.set_global(commands::keymap::Keymap::new(&settings.shortcuts));
let mut shared = shared::Shared::new(settings, session, config_dir, repaint.clone());
if separate {
    shared.separate();
}
cx.set_global(shared);
// …
cx.global::<shared::Shared>().update().start(Box::new(move || repaint()), leftovers);

// Shared::new: startet Threads, setzt die Sprache,
// konfiguriert filemar_remote::hub(), crate::commands::set_platform() …
```

```rust nachher crate::app_state::startup
//! The process's shared state: the stores and services every window uses, made and connected in one visible
//! order at the start, and finished at the exit. No constructor starts anything on its own.

pub(crate) struct Start {
    pub(crate) settings: Settings,
    pub(crate) session: Session,
    pub(crate) config_dir: PathBuf,
    pub(crate) separate: bool,
    pub(crate) repaint: Repaint,
}

pub(crate) fn install(start: Start, cx: &mut App) {
    let platform = filemar_platform::current();
    crate::commands::set_platform();
    let discovery = Discovery::start(platform, start.config_dir.clone());
    let mut settings = start.settings;
    apply_language(&settings, discovery.system_language());
    // The first start names Finder's color tags in the UI language.
    settings.tags.get_or_insert_with(filemar_core::tags::defaults);
    cx.set_global(discovery);

    cx.set_global(Updater::new(&settings));
    let network = NetworkMonitor::start(start.repaint.clone());
    network.set_pair_folders(pair_folders(&settings));
    cx.set_global(network);
    cx.set_global(TagIndexService::start(start.config_dir.clone(), platform.path_case()));
    connect_remote(start.repaint); // SSH-Agent und Redraw für filemar_remote::hub()

    cx.set_global(StoreNotices::default());
    cx.set_global(SessionStore::new(start.session, start.config_dir.clone(), start.separate));
    cx.set_global(SettingsStore::new(settings, start.config_dir));
    SettingsStore::follow(cx, |s, cx| apply_language(s, Discovery::get(cx).system_language()));
    SettingsStore::follow(cx, |s, cx| keymap::apply(&s.shortcuts, cx));
    SettingsStore::follow(cx, |s, cx| NetworkMonitor::get(cx).set_pair_folders(pair_folders(s)));
    SettingsStore::follow(cx, |s, cx| Updater::get(cx).configure(s));
}

/// Writes what is pending and stops the saver threads and the tag index (at exit).
pub(crate) fn finish(cx: &mut App) {
    SettingsStore::finish(cx);
    SessionStore::finish(cx);
    cx.update_global::<TagIndexService, _>(|t, _| t.finish());
}
```

Die Follower stehen in derselben Reihenfolge wie heute in `apply_settings`. `shared.rs` wird gelöscht, ebenso
`SystemAgent` dort (zieht nach `startup`).

## 2g (optional, gehört zu Review-Punkt 6) `ViewHost` schmaler

Die „Empfohlene Reihenfolge“ nennt beides zusammen. Nach 2e ist es klein:

```rust vorher filemar_view::view_host
fn change_settings_if(&self, cx: &mut App, f: &mut dyn FnMut(&mut Settings) -> bool) -> bool;
fn change_session(&self, cx: &mut App, f: &mut dyn FnMut(&mut Session));
```

```rust nachher filemar_view::view_host
/// Changes the views' sections of the settings (each view its own, through its `ViewSection`).
fn change_views(&self, cx: &mut App, f: &mut dyn FnMut(&mut ViewSections) -> bool) -> bool;
/// Changes the views' sections of the session (the platformer's remembered folder kinds).
fn change_view_session(&self, cx: &mut App, f: &mut dyn FnMut(&mut ViewSections) -> bool) -> bool;
```

- Einstellungen: Beide Aufrufer (Kalender, Metro) ändern schon nur `s.views` – reine Umstellung.
- Session: Der einzige Aufrufer war der Platformer, der sich die Theme-Familie jedes Ordners in
  `Session::plat_kinds` merkte (für eine Hysterese). Umgesetzt ohne Migration: `plat_kinds` und `plat::Remembered` sind
  entfernt, die Familie wird immer aus dem Inhalt ermittelt, `change_session` fällt aus dem Port. Ein altes
  `plat_kinds` in `session.json` wird ignoriert.
- Lesen (`settings()`, `session()`) bleibt: Views lesen viele allgemeine Felder (`show_thumbnails`, Animationen,
  Ordnerfarben, Scrollzeilen).

---

## Commits und Prüfung

Ein Commit pro Teilschritt, jeder baut und läuft für sich:

1. `2a` Updater, NetworkMonitor, TagIndexService als eigene Globals
2. `2b` StoreNotices
3. `2c` Discovery
4. `2d` SessionStore
5. `2e` SettingsStore mit Followern (der große, mechanische)
6. `2f` startup::install/finish, `shared.rs` gelöscht
7. `2g` `ViewHost` ändert nur noch die View-Abschnitte; `plat_kinds` entfernt

Nach jedem Schritt: `cargo build`, `cargo clippy --workspace`, `cargo test --workspace`, `cargo run -p filemar-i18n
-- check`. Von Hand mit `FILEMAR_CONFIG_DIR=<tmp>`: Start, Einstellung ändern (Sprache, Shortcut), Session nach
Neustart, Store-Karte (kaputte `settings.json`), `--new-window` mit Single Instance aus (separate).

Tests: `SettingsStore` bekommt einen Test, dass Follower in Reihenfolge laufen und die Version steigt
(`gpui::TestAppContext`, falls im Fork verfügbar; sonst entfällt er).

## Danach

- `Shared::get` gibt es nicht mehr; ein `grep` nach `Shared` ist leer.
- An jeder Funktion steht, welchen Store sie liest.
- Neue Folgen einer Einstellungsänderung sind eine Zeile in `startup::install`, keine Änderung am Store.
- Risiko: Lease-Panics, falls ein Follower `SettingsStore::read` aufruft. Die Signatur gibt ihm die Settings
  deshalb mit, und der Doc-Kommentar sagt es.

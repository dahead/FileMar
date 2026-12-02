# Code-Review filemar

Stand: 2026-12-02, Commit `19af554f`. Fokus: Pattern-Missbrauch, Anti-Patterns (z. B. God Objects) und Rust-Best-Practices.

## Umfang und Methode

Alle 18 Crates (rund 140.000 Zeilen) wurden nacheinander durchgesehen, aber nicht jede Zeile gelesen:

- **Vollständig gelesen:** `filemar-i18n`, `filemar-term`, `filemar-fs`, `filemar-core`, `filemar-remote`, `filemar-ui-base` und das View-Framework (`filemar-view`).
- **Kernteile gelesen:** `filemar-platform` (Traits, Linux-Kern, IPC, Sandbox, Windows-Stellen mit `unsafe` stichprobenartig) und das App-Crate `filemar` (`Shared`, Keymap, `FileList`, `Root`, Worker-Modell).
- **Verglichen und stichprobenartig gelesen:** die acht View-Crates und `filemar-scenes`.

Der Windows-Code wurde unter Linux weder gebaut noch gelintet.

## Gesamturteil

Die Codebasis ist überdurchschnittlich diszipliniert. Clippy läuft ohne Warnung durch, die Schichten sind sauber getrennt und `#[cfg]` steht nur im Platform-Crate. Es gibt fast kein `unwrap()` und keine Datei über 551 Zeilen. Die Probleme liegen in der Architektur: zwei God Objects, zu viel globaler Zustand, einige Stellen mit Strings statt Typen, und es gibt **keinen einzigen Test**.

## Schwerwiegend

### 1. Keine Tests und keine CI

- Im ganzen Baum gibt es kein `#[test]` und kein CI-Setup.
- Gerade die reinen Teile wären leicht zu testen:
  - Parser: `.po`, Plural-Regeln, ssh_config, sshsig, Tar und FTP-Listen
  - der VT-Emulator mit Reflow
  - Rename-Muster und Compare
  - `job_queue::plan` und die Physik in `plat/body.rs`
- Der Windows-Code wird in diesem Setup nie kompiliert. „Clippy ist sauber“ gilt also nur für Linux.

### 2. God Object `Shared`

`crates/filemar/src/shared.rs:20`

- Ein globales Objekt hält Settings, Session, zwei Saver, Locations, Shells, Updater, Netzwerk-Monitor, Tag-Index, Store-Notices und einen Places-Cache (`RefCell` in einem Global).
- Es wird **219-mal** über `Shared::get(cx)` als Service Locator aufgerufen.
- `Shared::new` startet Threads und konfiguriert den Remote-Hub: ein Konstruktor mit schweren Seiteneffekten.
- Vorschlag: in einzelne Globals oder Services aufteilen (`SettingsStore`, `SessionStore`, `Discovery`, …) und ihnen nur geben, was sie brauchen.

**Stand:** erledigt.

- `Shared` gibt es nicht mehr. An seiner Stelle stehen `SettingsStore`, `SessionStore`, `Discovery` und `StoreNotices` in `app_state`, dazu `Updater`, `NetworkMonitor` und `TagIndexService` als eigene Globals. Jede Funktion nennt den Store, den sie liest.
- Der Start steht an einer Stelle und in sichtbarer Reihenfolge (`app_state::startup::install`, am Ende `finish`). Threads starten nur Funktionen, die `start` heißen.
- Was aus einer Einstellungsänderung folgt (Sprache, Shortcuts, Ordner der Sync-Paare, Update-Prüfung), registriert der Start als Follower. Der Store kennt die Folgen nicht mehr.
- `ViewHost` ändert Settings nur noch über `change_views` (`ViewSections`).
- `ViewHost::change_session` ist entfernt: Sein einziger Nutzer, der Platformer, merkt sich die Theme-Familie der Ordner nicht mehr (`Session::plat_kinds` entfällt), sondern ermittelt sie immer aus dem Inhalt.

### 3. God Object `FileList`

`crates/filemar/src/list/mod.rs:66`

- 181 Methoden in `impl FileList`-Blöcken, verteilt über 40 Dateien, also eine Art Partial Class.
- Die Unter-Structs (`browsing`, `annotations`, `finding`, …) zerlegen nur die Daten. Das Verhalten bleibt auf `FileList`:
  - `browsing/budget.rs` greift auf `annotations`, `finding` und `rename` zu.
  - `canvas.rs` greift auf 8 von 11 Feldern zu.
- Das führt zu Shotgun Surgery.
- `Annotations` ist das Gegenbeispiel, wie es besser geht: Die Teile haben eigene Stamps und eigenes Verhalten.

**Stand:** erledigt, soweit es sinnvoll ist.

- Zustand und Regeln liegen bei den Teilen: Effects, Lifecycle-Ereignisse und der Ordner-Cache gehen an die Teile, und jeder Teil setzt sich selbst zurück und legt seinen Anteil im Cache ab.
- Die sichtbaren Items baut die reine Funktion `list::shaping::shape()`. Die Teile liefern ihre Stufe, `rebuild_view` fährt die Stufen nicht mehr selbst.
- Nachrichten des Loaders (`ReadNote`) und der Worker (`BrowsingMsg`, `AnnotationMsg`) gehen an den Teil, dem sie gehören.
- `canvas.rs` ändert Zustand nur noch in `prepare()`. Beim Malen werden die Teile nur gelesen.
- `browsing/budget.rs` fragt `items_pinned()`, und die Teile antworten mit `pins_items()`. `stamp.rs` hasht die `stamp()` der Teile, statt 20 Felder aufzuzählen.
- Logik eines Teils ist Methode des Teils: `LookState::folder_state`/`follow` (gespeicherte Ordneransicht),
  `CompareMarks::next_difference`/`differences` (Unterschiede finden), `Selection::select_exactly`,
  `SelectionSummary::can_extract`. Die Durchreicher `is_read_only`, `is_remote`, `has_local_items`,
  `selected_archives`, `selected_folders` und `can_extract` sind weg; die Aufrufer fragen `place_kind()` und
  `selection_summary()`.
- Bewusst offen: Es bleiben 176 Methoden in 31 Dateien (gleich gezählt wie vorher 181). Übrig sind Koordination und
  die API für den Fenstercode; weiter zu zerlegen würde nur Weiterleitungen erzeugen (Middle Man). Wo `FileList`
  wirklich koordiniert, greift es weiter auf mehrere Teile zu: Navigation (`show_folder`), Lesen des Ordners
  (`receive_listing`) und Worker-Ergebnisse, die das Listing ändern.

### 4. Debug-Ausgabe als persistenter Schlüssel

`crates/filemar/src/commands/keymap.rs:58-65`

- `id(cmd) = format!("{cmd:?}")` landet in `settings.shortcuts`.
- Benennt man eine Variante von `Cmd` um, gehen die Tastenkürzel der Nutzer stillschweigend verloren.
- `ModeId` hat sogar ein handgeschriebenes `Debug`, nur damit dieser Vertrag hält (`filemar-core/src/kinds.rs:12`).
- Vorschlag: explizite, stabile IDs pro Kommando, so wie es die View-Kommandos mit `spec.key` schon machen.

## Mittel

### 5. `Settings` als God Struct

`filemar-core/src/settings/record.rs:17`

- Rund 60 `pub`-Felder mischen Präferenzen, UI-Layout (`preview_width`, `shelf_height`, `sidebar_zoom`), Updater, Terminal, Cloud und Keymap.
- `update_url` ist eine Liste, die mit `;` getrennt in einem String steht.
- Invarianten werden nur beim Laden durch `normalized()` hergestellt.
- `session::TabState` mischt persistierte Daten mit Laufzeitzustand (`#[serde(skip)] compare_here`, `TerminalState::live`).

**Stand:** erledigt. Die Dateiformate sind gleich geblieben, es gibt keine Migration.

- `Settings` besteht aus Gruppen (`appearance`, `list`, `search`, `layout`, `navigation`, `windows`, `terminal`,
  `tools`, `updates`), jede mit eigenem `Default`. Mit `#[serde(flatten)]` bleibt `settings.toml` flach.
  `renderer` ist entfallen.
- Die Wertebereiche liegen in Typen (`ScrollLines`, `PaneZoom`, `Columns`, `IconSizes`, `LargeIconSize`). Sie
  gelten beim Lesen und bei jeder Änderung. `normalized()` macht nur noch, was mehr als einen Wert braucht: die
  Groß-/Kleinschreibung der Ordnerfarben und die Höchstzahl gespeicherter Ordneransichten.
- Die Update-Quellen sind im Speicher eine Liste (`UpdateSources`), in der Datei weiter Text mit `; `. Doppelte
  und leere Einträge verschwinden schon beim Speichern.
- `TabState` enthält nur noch, was gespeichert wird. `compare_here` und die geparkten Shells stehen in `TabHere`.
  Das reist in `TabBundle` mit, beim Öffnen eines neuen Fensters (`open_window`) und für Fenster, die im Tray warten.
- Bewusst offen: Die Schlüssel von `shortcuts` (Punkt 4) und getrennte Store-Versionen je Gruppe.

### 6. Verkapselung nur dem Namen nach

- `ListCore` (`filemar-view/src/core/list_core.rs:81-132`) hat für jedes Feld einen Getter und ein `_mut`. Das sind faktisch öffentliche Felder, und Invarianten zwischen Auswahl, Anzeige und Inhalt sind nicht geschützt.
- `ViewHost` (`filemar-view/src/view_host.rs:19-31`) gibt jeder View die ganze `Settings` und `Session` zum Ändern. Das ist wieder ein Service Locator, obwohl `ViewSections` genau dafür gedacht wäre.
- `ViewCx` besteht aus etwa 28 Methoden, die nur an `ListFacts` weiterleiten (Middle Man).

### 7. Uneinheitliche Fehlerbehandlung

- `OpError { message: String }` (`filemar-fs/src/transfer/file_ops/op.rs:59`) macht aus einem `io::Error` sofort einen String. Die UI kann danach nicht mehr nach `ErrorKind` unterscheiden.
- Daneben gibt es sauber typisierte Fehler (`RenameError`, `UpdateError`, `ImportError`).
- `compile() -> Result<_, ()>` in `rename/mod.rs` verwirft die Fehlerursache ganz.

### 8. Strings statt Typen

- Virtuelle Orte reisen als magische Pfade (`"::ThisPC"`, `"::Tag:Red"`, `"::Compare:12"` in `path/place/text.rs`), Remote-URLs als `PathBuf`.
- Fenster-, Gruppen- und Tab-IDs sind `String`, ebenso Laufwerks-Schlüssel und `TabState.path`.
- `Place`, `PlaceKind` und `LocalPath` sind gut gemacht, greifen aber nur dort, wo sie auch verwendet werden.

**Stand:** teilweise erledigt.

- Fenster- und Gruppen-IDs sind jetzt `WindowId` und `GroupId` in `filemar-core::session`. Ein Fenster eines anderen Prozesses ist ein `WindowRef`. `session.json` und das Format zwischen den Prozessen sind unverändert. Tab-IDs waren schon `u64`.
- Sidebar-Zeilen, die ein Laufwerk einhängen oder einen Server verbinden, haben keinen erfundenen Pfad mehr (`::Mount:`, `::Server:`).
- Laufwerks-Schlüssel der Job-Queue sind `DriveKey`.
- Bewusst offen: Virtuelle Orte und Server-URLs bleiben Text in `PathBuf`, `TabState.path` bleibt `String`. Nur das Place-Modul liest und schreibt diese Textform, und alles andere fragt `PlaceKind`. Für einen durchgehenden `Place`-Typ müsste der ganze Navigationspfad umgebaut werden (Tabs, Verlauf, Befehle), und beim Laden der Session bräuchte es die `PlaceRules`. Der Nutzen steht dazu in keinem Verhältnis.

### 9. Ersetzen auf Servern ist nicht atomar

- `RemoteVfs` überschreibt `Vfs::replace` nicht.
- Damit gilt die Default-Version „erst Ziel löschen, dann umbenennen“ (`filemar-fs/src/vfs/local.rs:66`). Scheitert das Umbenennen, ist die alte Datei weg.
- Abhilfe: die SFTP-Erweiterung `posix-rename@openssh.com` nutzen.

### 10. Blockierendes I/O in `AsyncWrite::poll_write`

`filemar-remote/src/agent.rs:69-77`

- Die Agent-Pipe liest und schreibt blockierend auf einem Tokio-Runtime mit nur zwei Worker-Threads.
- Das blockiert Keepalives und andere SSH-Sessions.
- Abhilfe: `spawn_blocking` oder ein asynchroner Socket.

### 11. `unsafe` uneinheitlich dokumentiert (Windows)

- Etwa 323 `unsafe`-Stellen, aber nur rund 209 `SAFETY`-Kommentare.
- Am größten sind die Lücken in `tray.rs` (25 Stellen, 0 Kommentare), `registry.rs` (17/2), `drives.rs` (12/0), `gdi.rs` (11/0) und `clipboard.rs` (14/2).
- Empfehlung: `clippy::undocumented_unsafe_blocks` und `unsafe_op_in_unsafe_fn` als Workspace-Lints einschalten.

### 12. Ein Thread pro Aufgabe

`filemar-ui-base/src/worker.rs`

- Jede Navigation startet neue OS-Threads (`list-folder`, `disk-space`, `watch-stat`).
- Hängt ein Netzlaufwerk, sammeln sich blockierte Threads an.
- An 23 Stellen wird das Ergebnis von `let _ = worker::start(…)` verworfen. Schlägt das Starten fehl, merkt man es nicht.
- Icons und Thumbnails nutzen dagegen schon einen Pool, das ist gut.

**Stand:** erledigt.

- Jeder Thread-Start hat eine Folge. Nutzeraktionen, Scans der Views und die Suche starten über `worker::spawn`
  (Meldung an den Nutzer). Scheitert der Start, endet „liest …“: Die View zeigt ihren leeren Zustand, die Suche
  gilt als beendet. Hintergrundarbeit startet über `worker::detach` (nur ins Log). `let _ =` vor einem Thread-Start
  gibt es nicht mehr. Der Reaper des Remote-Hubs gilt erst als gestartet, wenn er läuft, sonst folgt beim nächsten
  Verbinden ein neuer Versuch.
- Die Arbeit beim Navigieren (`list-folder`, `disk-space`, `watch-stat`, `folder-sizes`) läuft in `worker::Lanes`,
  einer Spur pro Laufwerk (`DriveKey`). Pro Spur läuft höchstens ein Thread, und höchstens eine Aufgabe wartet. Ein
  hängendes Laufwerk bindet also nur seine eigene Spur. Ein Lesevorgang, der länger als `list.drive_timeout_secs`
  (nur in `settings.toml`, Default 30 s) still bleibt, zeigt „Das Laufwerk antwortet nicht“.
- `trace` zählt die Worker-Threads pro Name. Mit `FILEMAR_TRACE` stehen die laufenden Threads und die Spitze beim
  Beenden im Trace.

### 13. Viel verstreuter globaler Zustand

- Sprache und Datumsformat (`RwLock` in `filemar-fs/src/listing/datetime.rs:243`), View-Registry, Remote-Hub mit Reaper-Thread, Archiv-Cache, `SYSTEM_ACCENT` (nur einmal setzbar) und rund 16 GPUI-Globals.
- Das erschwert Tests und lässt die Initialisierungsreihenfolge implizit wichtig werden.

**Stand:** erledigt. Ziel war nicht „keine Globals“, sondern ein benannter Besitzer, genau ein Setter und ein Grund
für jeden globalen Zustand.

- Das Datumsformat liegt in `ui-base::format` und wird mit der Sprache von `apply_locale` gesetzt. Die Views lesen
  es über `ViewCx::date_format`. Die Sprache selbst bleibt prozessweit, wie bei gettext.
- Die View-Registry hat kein `OnceLock` mehr: `ViewSlots` kennt seine Registry, die App liest ihre `static VIEWS`.
- Der System-Akzent ist das GPUI-Global `SystemAccent` und wird bei jedem Lesen neu gesetzt.
- Der Remote-Hub wird mit `filemar_remote::install(HubConfig)` gebaut (Agent, Listener, Log), der Reaper startet
  dort.
- Die prozessweiten Caches haben eine Grenze und einen Grund im Kommentar. `REAL_FOLDERS` ist durch
  `list.max_learned_folders` begrenzt (nur in `settings.toml`, Default 4096), die ältesten Einträge gehen zuerst.
- `startup::install` setzt allen prozessweiten Zustand und die GPUI-Globals der App. Was dort nicht entsteht, wird
  bei Bedarf angelegt (`default_global` oder das `ensure` seines Moduls) oder mit `try_global` gelesen. Jeder
  `static` mit Zustand sagt in einer Zeile, wer ihn setzt und warum er global ist.
- Bewusst offen: Die Monospace-Familie wird erst beim ersten Zeichnen bestimmt, weil das Lesen der Schriftliste den
  Start verlangsamen würde.

### 14. Copy & Paste zwischen `filemar-view-fps` und `filemar-view-plat`

- `labels::plate` ist bis auf das Konstanten-Präfix identisch (`filemar-view-fps/src/labels.rs:39`, `filemar-view-plat/src/labels.rs:24`), ebenso `hud::toast`.
- `key_label` und `paint_crumbs` sind fast gleich.
- In `hud`, `panels` und `theme` stehen jeweils 20 bis 47 identische Zeilen.
- Vorschlag: ein gemeinsames HUD- und Panel-Kit für beide Spiel-Views.

## Kleiner

- **Schichtverletzung:** Das generische View-Framework importiert view-spezifische Typen (`scenes::plat::Measured`, `scenes::scape::FileClass` und `Tree`). **Stand:** behoben. `filemar-scenes` ist aufgelöst: Ordnerbaum und Dateiklassen liegen in `filemar_fs::tree`, das Messen vor dem Papierkorb in `filemar_fs::transfer`, jedes übrige Modell im `model` seiner View-Crate.
- **Seiteneffekte in `Drop`:** `Upload::drop` löscht übers Netz, der Windows-`Stream` leert die Pipe in `Drop`, und `ExitWatch` beendet den Prozess nach 4 s mit `exit(0)`, was einen erzwungenen Abbruch verschleiert.
- **Verschwiegene Lesefehler:** `LocalFs::list` verwirft fehlerhafte Einträge über `filter_map(Result::ok)`. Bei Kopie, Suche und Ordnergröße fehlen unlesbare Einträge ohne Meldung. Beim Verschieben ist das sicher, weil nur Kopiertes gelöscht wird.
- **Uneinheitliches Poisoning:** meist `unwrap_or_else(into_inner)`, aber `.lock().unwrap()` in `linux/mime.rs` und `windows/tray.rs`.
- **Interning per `Box::leak`:** in `ModeId::intern` und `registry::empty_of`. `ViewSlots.left` ist eine `u64`-Bitmaske und begrenzt damit auf 64 Views.
- **Kleinigkeiten:**
  - Remote-Passwörter liegen als einfacher `String` im globalen Hub.
  - Verschlüsselte SSH-Keys werden stillschweigend übersprungen.
  - Es gibt zwei Punkttypen (`P2 = [f32; 2]` neben `V2`), und `pp()` ist fünfmal in `scape` kopiert.
  - Deutsche und englische Literale („copy of“, „kopie von“) stehen direkt in der Domänenlogik (`compare/files/keep.rs`).

## Was gut gemacht ist

- **Sichere Archiv-Entpackung:** Zip-Slip wird abgefangen, nichts wird durch Links geschrieben, Links entstehen zuletzt, `create_new` mit Temp-Datei und Umbenennen.
- **Robuste Update-Prüfung:** sshsig mit `verify_strict`, Key-Pinning, Namespace-Prüfung, SHA-256 von Paket und Programm, Target-Check, kein Downgrade, nur HTTPS.
- **Saubere Kopier- und Verschiebe-Logik:** Die Transfer-Engine ist klar zerlegt (`Engine`, `Copier`, `Planner`, `ConflictAsk`). Abbruch läuft typisiert über `Cancelled`, und beim Verschieben per Kopie wird nur entfernt, was wirklich kopiert wurde.
- **Datenorientiertes Listing:** Namens-Arena, `FileItem` mit 56 Byte (zur Compile-Zeit geprüft), Newtypes `ItemIx` und `ItemVec`.
- **Atomares Speichern:** `write_atomic` mit Temp-Datei, fsync, Umbenennen und fsync des Ordners. Beim Laden wird kaputte Konfiguration als `.bad` gesichert.
- **Gute Sicherheitsgrundlagen auf Linux:** private Socket-Ordner mit Peer-Credential-Prüfung (`SO_PEERCRED`), Größenlimits und Timeouts bei der IPC, Thumbnailer in einer bwrap-Sandbox.
- **Sauber geschnittene Traits:** `Platform` ist in 12 Area-Traits aufgeteilt, die View-Rollen-Traits haben Defaults.
- **Durchdachte Undo-Logik:** Undo arbeitet mit Inverse-Commands, und Redo wird nur aus dem gebaut, was tatsächlich rückgängig gemacht wurde.

## Empfohlene Reihenfolge

1. Unit-Tests für die reinen Crates schreiben und eine CI aufsetzen, die auch das Windows-Target baut und lintet.
2. Stabile Keymap-IDs statt `Debug`-Text einführen, mit einer Migration der bestehenden Settings.
3. `Shared` aufteilen und `ViewHost` auf Lesen plus `ViewSections` beschränken.
4. `FileList` nach Verantwortung zerlegen, nicht nach Datenfeldern.
5. Fehler typisiert lassen (`OpError` mit `ErrorKind` oder einem eigenen Enum), atomares Remote-Replace, die blockierende Agent-Pipe beheben und die `unsafe`-Lints aktivieren.

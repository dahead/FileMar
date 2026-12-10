# Code-Review filemar

Stand: 2026-12-02, Commit `19af554f`. Fokus: Pattern-Missbrauch, Anti-Patterns (z. B. God Objects) und Rust-Best-Practices.

## Umfang und Methode

Alle 18 Crates (rund 140.000 Zeilen) wurden nacheinander durchgesehen, aber nicht jede Zeile gelesen:

- **Vollständig gelesen:** `filemar-i18n`, `filemar-term`, `filemar-fs`, `filemar-core`, `filemar-remote`, `filemar-ui-base` und das View-Framework (`filemar-view`).
- **Kernteile gelesen:** `filemar-platform` (Traits, Linux-Kern, IPC, Sandbox, Windows-Stellen mit `unsafe` stichprobenartig) und das App-Crate `filemar` (`Shared`, Keymap, `Root`, Worker-Modell).
- **Verglichen und stichprobenartig gelesen:** die acht View-Crates und `filemar-scenes`.

Der Windows-Code wurde unter Linux weder gebaut noch gelintet.

## Gesamturteil

Die Codebasis ist überdurchschnittlich diszipliniert. Clippy läuft ohne Warnung durch, die Schichten sind sauber getrennt und `#[cfg]` steht nur im Platform-Crate. Es gibt fast kein `unwrap()` und keine Datei über 551 Zeilen. Die Probleme liegen in der Architektur: ein God Object, zu viel globaler Zustand, einige Stellen mit Strings statt Typen, und es gibt **keinen einzigen Test**.

## Schwerwiegend

### 1. Keine Tests und keine CI

- Im ganzen Baum gibt es kein `#[test]` und kein CI-Setup.
- Gerade die reinen Teile wären leicht zu testen:
  - Parser: `.po`, Plural-Regeln, ssh_config, sshsig, Tar und FTP-Listen
  - der VT-Emulator mit Reflow
  - Rename-Muster und Compare
  - `job_queue::plan` und die Physik in `plat/body.rs`
- Der Windows-Code wird in diesem Setup nie kompiliert. „Clippy ist sauber“ gilt also nur für Linux.

**Stand:** CI erledigt, Tests offen.

- Der Forgejo-Workflow `check` läuft bei jedem Push auf `main` und bei Pull Requests auf dem eigenen Runner: `cargo fmt -- --check`, clippy für den Workspace unter Linux, clippy für `filemar-platform` mit dem Target `x86_64-pc-windows-gnu` (Warnungen sind jeweils Fehler) und `filemar-i18n check`. Der erste Lauf war grün und dauerte knapp acht Minuten.
- Der Windows-Code wird damit gelintet, aber weder gelinkt noch ausgeführt.
- Offen: Unit-Tests. Es gibt weiterhin kein `#[test]`, und der Workflow führt kein `cargo test` aus.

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

### 3. Debug-Ausgabe als persistenter Schlüssel

`crates/filemar/src/commands/keymap.rs:58-65`

- `id(cmd) = format!("{cmd:?}")` landet in `settings.shortcuts`.
- Benennt man eine Variante von `Cmd` um, gehen die Tastenkürzel der Nutzer stillschweigend verloren.
- `ModeId` hat sogar ein handgeschriebenes `Debug`, nur damit dieser Vertrag hält (`filemar-core/src/kinds.rs:12`).
- Vorschlag: explizite, stabile IDs pro Kommando, so wie es die View-Kommandos mit `spec.key` schon machen.

**Stand:** erledigt. Die Schlüssel in `settings.toml` sind gleich geblieben, es gibt keine Migration.

- Jedes Kommando hat eine eigene, ausgeschriebene ID (`CommandId` in `filemar-core::shortcuts`): ein Name, mit dem Argument in Klammern, wo es eines gibt (`NewTab`, `SwitchTab(3)`, `View(details)`). Eine Variante von `Cmd` oder den Typ eines Arguments umzubenennen ändert die Settings-Datei nicht mehr.
- `Settings::shortcuts` ordnet einer `CommandId` ein `Binding` zu. Ein gespeichertes Kürzel für ein Kommando, das diese Version nicht kennt, bleibt unverändert erhalten.
- Das Kommando einer View hat die ID, die ihr `spec.key` nennt. `ModeId` leitet `Debug` ab, das handgeschriebene `Debug` gibt es nicht mehr.

## Mittel

### 4. `Settings` als God Struct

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
- Bewusst offen: getrennte Store-Versionen je Gruppe.

### 5. Verkapselung nur dem Namen nach

- `ListCore` (`filemar-view/src/core/list_core.rs:81-132`) hat für jedes Feld einen Getter und ein `_mut`. Das sind faktisch öffentliche Felder, und Invarianten zwischen Auswahl, Anzeige und Inhalt sind nicht geschützt.
- `ViewHost` (`filemar-view/src/view_host.rs:19-31`) gibt jeder View die ganze `Settings` und `Session` zum Ändern. Das ist wieder ein Service Locator, obwohl `ViewSections` genau dafür gedacht wäre.
- `ViewCx` besteht aus etwa 28 Methoden, die nur an `ListFacts` weiterleiten (Middle Man).

**Stand:** erledigt.

- `ListCore` ändert die Items, ihre Reihenfolge und die Auswahl nur über benannte Operationen, die sie zusammen
  halten (`core::items`): `append_items`, `replace_items`, `take_items`/`restore_items` (der Ordner-Cache hält
  `Items`), `clear_items`, `apply_changes`, `remove_items`, `replace_item`, `edit_items`, `change_order`,
  `take_shown`/`set_shown`. Die Auswahl ist immer so lang wie die Items, entfernte Items sind weder ausgewählt noch
  Cursor oder Anker, und ausgewählt ist nur Angezeigtes. `content_mut`, `shown_mut`, `sel_mut` und `parts()` gibt
  es nicht mehr; `Content` und `Shown` sind außerhalb des Cores nur lesbar.
- Die Gesten des Nutzers laufen über `ListCore::select()` (`Selecting`): Bereich, alles, umkehren, Band. `resize`,
  `reset` und `keep_only` sind dort nicht erreichbar.
- Mit `_mut` bleiben `viewport`, `pointer` und `deep`: Sie hängen von nichts anderem im Core ab (Geometrie des
  letzten Malens, laufende Geste, die Bücher der Bibliothek).
- `ViewHost` gibt statt der `Session` nur noch `recent_folders` und statt der `Settings` zwei schmale Werte:
  `prefs()` (`ViewPrefs`: Bewegung, Thumbnails, Streifen, Scroll-Zeilen, versteckte Dateien, Ordnerfarben, Tags,
  Favoriten, gespeicherte Suchen) und `view_sections()` (die eigenen Abschnitte der Views). `settings()` und
  `settings_version()` gibt es nicht mehr; keine View nennt den Typ `Settings`. Die App baut `ViewPrefs` an einer
  Stelle (`app_state::view_prefs`), geändert wird weiter über `change_views`.
- Eine View erfährt von den Einstellungen durch `ViewLife::settings_changed`: wenn ihr Zustand entsteht, bei jeder
  Einstellungsänderung und bei „Aktualisieren“. Dort liest sie ihren eigenen Abschnitt und leitet ab, was Malen und
  Eingabe brauchen (`Prefs` in der First-Person-View, im Platformer, in der Landschaft und der Zeitleiste). Vorher
  lasen die Views an 87 Stellen bei jedem Frame aus `Settings`, der eigene Abschnitt kostete jedes Mal einen Lock.
  Auch die klassischen Views der App lesen Thumbnails, Streifen, Scroll-Zeilen, Ordnerfarben und Tags aus `ViewPrefs`.
- `ViewCx` leitet nur noch weiter, was den Core dazugibt (Namen, Orte, Marken pro Item). Was die Liste ohne Core weiß
  (Suche, Filter, Lesefehler, Speicherplatz, Type-Ahead, Suchmarken, Look, Tag-Farben), ist ein Wert:
  `ListStatus` über `vcx.status()`.

### 6. Uneinheitliche Fehlerbehandlung

- `OpError { message: String }` (`filemar-fs/src/transfer/file_ops/op.rs:59`) macht aus einem `io::Error` sofort einen String. Die UI kann danach nicht mehr nach `ErrorKind` unterscheiden.
- Daneben gibt es sauber typisierte Fehler (`RenameError`, `UpdateError`, `ImportError`).
- `compile() -> Result<_, ()>` in `rename/mod.rs` verwirft die Fehlerursache ganz.

**Stand:** erledigt.

- `OpError` trägt eine `OpCause` statt eines Strings (`Io(IoFailure)`, `NotFound`, `AlreadyExists`, `Collision`, …). Nur was ein anderes Programm in eigenen Worten meldet (System-Papierkorb, Sync-Programm), bleibt Text (`OpCause::Reported`).
- `compile` gibt `Result<Option<Regex>, RegexError>` zurück. Im Code steht kein `Result<_, ()>` mehr und kein `Result<_, String>` außer `windows::pipe_security`.
- Weitere typisierte Fehler: `ConnectError`, `RemoteError`, `PlatformError`, `DownloadError`, Hinweise als `Notice { kind, severity }`.

### 7. Strings statt Typen

- Virtuelle Orte reisen als magische Pfade (`"::ThisPC"`, `"::Tag:Red"`, `"::Compare:12"` in `path/place/text.rs`), Remote-URLs als `PathBuf`.
- Fenster-, Gruppen- und Tab-IDs sind `String`, ebenso Laufwerks-Schlüssel und `TabState.path`.
- `Place`, `PlaceKind` und `LocalPath` sind gut gemacht, greifen aber nur dort, wo sie auch verwendet werden.

**Stand:** erledigt.

- Fenster- und Gruppen-IDs sind `WindowId` und `GroupId` in `filemar-core::session`, ein Fenster eines anderen Prozesses ist ein `WindowRef`, Tab-IDs sind ein eigener Typ. Laufwerks-Schlüssel der Job-Queue sind `DriveKey`.
- Orte sind durchgehend das Enum `Place` in `filemar-fs` (`Folder`, `Archive`, `Remote`, `ThisPc`, `Trash`, `Jobs`, `Shares`, `Tag`, `SavedSearch`, `Compare`): Navigation, Tabs, Verlauf, Befehle, Views und Session tragen es. `TabState` hält einen `Place`, keinen String.
- Die Textform (`::ThisPC`, `::Tag:Red`, `\\server`, `sftp://…`) gibt es nur noch an der Grenze, in `path::place::text_form`: beim Speichern, beim Laden und in der Adresszeile. `session.json` ist unverändert, es gab keine Migration.
- Server-Pfade sind `ServerPath` mit `ServerAddress`, Pfade in Archiven `ArchivePath`; `PlaceKind`, `into_path()` und die Präfix-Prüfungen sind weg.
- Der Grundsatz gilt für ganz filemar: Programminterne Bedeutung (Orte, IDs, Schlüssel, Arten, Zustände) ist ein Typ bzw. Enum. Strings sind für übersetzte Texte, Daten des Nutzers und die Grenzen nach außen.

### 8. Ersetzen auf Servern ist nicht atomar

- `RemoteVfs` überschreibt `Vfs::replace` nicht.
- Damit gilt die Default-Version „erst Ziel löschen, dann umbenennen“ (`filemar-fs/src/vfs/local.rs:66`). Scheitert das Umbenennen, ist die alte Datei weg.
- Abhilfe: die SFTP-Erweiterung `posix-rename@openssh.com` nutzen.

**Stand:** erledigt.

- `RemoteVfs::replace` geht an `RemoteFs::replace`. `Vfs::replace` hat keine Default-Version mehr, „erst löschen, dann umbenennen“ gibt es nirgends mehr.
- SFTP ersetzt mit `posix-rename@openssh.com` in einem atomaren Schritt. Weil `SftpSession` aus russh-sftp die Extensions des Servers weder nennt noch sendet, öffnet `SftpFs` dafür beim ersten Ersetzen einen zweiten SFTP-Kanal als `RawSftpSession`.
- Server ohne die Erweiterung (und FTP) ersetzen mit `replace_by_renames`: Das alte Ziel wird erst zur Seite umbenannt (versteckter Temp-Name) und erst gelöscht, wenn die neue Datei ihren Namen hat. Scheitert das, bekommt das alte Ziel seinen Namen zurück. Nicht atomar, aber die alte Datei geht nie verloren.
- Tests: `server::port::tests` prüft `replace_by_renames` gegen einen Server im Speicher (Erfolg, abgelehnte Umbenennungen, fehlende Quelle). Beide Wege wurden außerdem gegen einen lokalen OpenSSH-sftp-server geprüft (dessen Log zeigt `posix-rename` bzw. die drei Umbenennungen und das Zurückbenennen).

### 9. Blockierendes I/O in `AsyncWrite::poll_write`

`filemar-remote/src/agent.rs:69-77`

- Die Agent-Pipe liest und schreibt blockierend auf einem Tokio-Runtime mit nur zwei Worker-Threads.
- Das blockiert Keepalives und andere SSH-Sessions.
- Abhilfe: `spawn_blocking` oder ein asynchroner Socket.

**Stand:** erledigt.

- Jeder Austausch mit dem Agent (Anfrage schreiben, Antwort lesen) läuft per `spawn_blocking` im Blocking-Pool der Runtime. `AgentPipe` pollt nur noch dessen Ende: `poll_write` gibt die vollständige Anfrage ab, `poll_flush` und `poll_read` warten auf die Antwort. Kein Thread der Runtime wartet auf den Agent, egal wo der Login gepollt wird.
- Zuvor lief der Login über `runtime::block_on` auf dem aufrufenden Thread, sodass das Blockieren dort lag und nicht auf den zwei Workern. Das war aber nur ein Zufall des Aufrufers.
- Ein Test (`agent::tests`) lässt `AgentClient` gegen einen langsamen Fake-Agent auf einer Runtime mit einem Thread laufen; eine zweite Aufgabe läuft währenddessen weiter (mit dem alten Code stand sie still).

### 10. `unsafe` uneinheitlich dokumentiert (Windows)

- Etwa 323 `unsafe`-Stellen, aber nur rund 209 `SAFETY`-Kommentare.
- Am größten sind die Lücken in `tray.rs` (25 Stellen, 0 Kommentare), `registry.rs` (17/2), `drives.rs` (12/0), `gdi.rs` (11/0) und `clipboard.rs` (14/2).
- Empfehlung: `clippy::undocumented_unsafe_blocks` und `unsafe_op_in_unsafe_fn` als Workspace-Lints einschalten.

**Stand:** erledigt.

- Jeder `unsafe`-Block und jedes `unsafe impl` hat einen `SAFETY`-Kommentar direkt darüber, der sagt, warum genau diese Stelle stimmt (Länge des Puffers, NUL am Ende, wem das Handle gehört, auf welchem Thread).
- `clippy::undocumented_unsafe_blocks` und `unsafe_op_in_unsafe_fn` sind Workspace-Lints. Eine neue Stelle ohne Kommentar ist eine Clippy-Warnung.
- Das Platform-Crate lässt sich unter Linux für Windows linten: `cargo clippy -p filemar-platform --target x86_64-pc-windows-gnu -j4`. Das läuft ohne Warnung.
- Dabei gefunden und behoben: `drives::remembered_mappings` las den lokalen Namen jeder gemerkten Netzwerkverbindung als String. Bei einer Verbindung ohne Laufwerksbuchstaben ist er ein Null-Zeiger, und das Lesen wäre abgestürzt.
- Text für Windows hat eigene Typen statt `&[u16]`: `WideString` endet mit NUL und hat keine NUL im Inneren (sonst `InvalidInput`), `KernelPath` ist ein Pfad für die Dateifunktionen des Kerns (lange Pfade mit `\\?\`), `ShellPath` ein Pfad für die Shell (ohne dieses Präfix). `volume_label`, `bin_settings`, `icons::file_info`, `icons::icon` und `create_instance` verlangen diese Typen; die Funktionen `wide`, `wide_path` und `wide_shell` gibt es nicht mehr.

### 11. Ein Thread pro Aufgabe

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

### 12. Viel verstreuter globaler Zustand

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

### 13. Copy & Paste zwischen `filemar-view-fps` und `filemar-view-plat`

- `labels::plate` ist bis auf das Konstanten-Präfix identisch (`filemar-view-fps/src/labels.rs:39`, `filemar-view-plat/src/labels.rs:24`), ebenso `hud::toast`.
- `key_label` und `paint_crumbs` sind fast gleich.
- In `hud`, `panels` und `theme` stehen jeweils 20 bis 47 identische Zeilen.
- Vorschlag: ein gemeinsames HUD- und Panel-Kit für beide Spiel-Views.

**Stand:** erledigt. Das Modul `explore` in `filemar-view` (Tastenbelegung, Aktionen, getragene Dateien, Schilder, Toast, Brotkrumen, besuchte Ordner, Treffer in Panels, Pixel-Canvas) ersetzt die Kopien in der First-Person-View und im Platformer; jede der früher kopierten Funktionen gibt es einmal.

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
4. Fehler typisiert lassen (`OpError` mit `ErrorKind` oder einem eigenen Enum), atomares Remote-Replace, die blockierende Agent-Pipe beheben und die `unsafe`-Lints aktivieren.

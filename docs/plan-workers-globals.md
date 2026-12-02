# Plan: Worker-Threads und globaler Zustand

Status: **final**. Die Entscheidungen vom 2026-12-02 sind eingearbeitet.

Zwei Punkte des Code-Reviews vom 2026-12-02:

- **Ein Thread pro Aufgabe.** Jede Navigation startet neue OS-Threads (`list-folder`, `disk-space`, `watch-stat`).
  Hängt ein Netzlaufwerk, sammeln sich blockierte Threads an. Das Ergebnis von `worker::start` wird oft mit
  `let _ =` verworfen. Kann ein Thread nicht starten, merkt das niemand.
- **Verstreuter globaler Zustand:** Sprache, Datumsformat, View-Registry, Remote-Hub mit Reaper-Thread,
  Archiv-Cache, `SYSTEM_ACCENT` (nur einmal setzbar) und viele GPUI-Globals. Die Reihenfolge der Initialisierung
  wird dadurch stillschweigend wichtig.

Rahmen für alle Schritte:

- Es werden keine `#[test]`s geschrieben.
- Einzige Formatänderung: Zwei neue Schlüssel in `settings.toml` (Gruppe `list`, siehe W2 und G5), beide mit
  Default. Alte Dateien laden unverändert, es gibt keine Migration. Die Schlüssel stehen nur in der Datei und haben
  keinen Platz in den Einstellungsdialogen. Ihre Wertebereiche liegen in eigenen Typen, wie bei den übrigen Settings,
  und gelten beim Lesen und bei jeder Änderung.
- Neue UI-Texte sind Message-IDs mit Einträgen in `en.po` und `de.po` (`filemar-i18n update`, dann `check`).
- Jeder Schritt baut für sich, ist sauber in `cargo clippy --workspace` und `cargo fmt` und wird ein eigener Commit.

---

## Teil W: Worker

### Ausgangslage

Das Modul `worker` in `filemar-ui-base` ist die einzige Stelle, an der die App Threads startet:

| Funktion | Ergebnis | Fehler beim Start |
|---|---|---|
| `run`, `run_in`, `run_app` | geht an `done` auf dem UI-Thread | `done` bekommt `None` |
| `spawn` | geht eigene Wege | Meldung an den Nutzer und Log, gibt `bool` zurück |
| `start` | `io::Result<JoinHandle>` | entscheidet der Aufrufer |
| `service` | wie `start`, für langlebige Threads | entscheidet der Aufrufer |

Aufrufe heute: `start` 45, `spawn` 22, `service` 14, `run`/`run_in`/`run_app` 28. An **37 Stellen** steht
`let _ = …worker::start(…)` bzw. `let _ = …worker::service(…)`, das Ergebnis wird also verworfen:

| Art | Threads (Name) | Folge, wenn der Thread nicht startet |
|---|---|---|
| Auf Nutzeraktion | `open`, `open-file`, `create` (2×), `create-link`, `open-terminal`, `rename`, `clipboard`, `run-as-user`, `network-connect`, `update-download` | Die Aktion passiert nicht, ohne Meldung. |
| Scan einer View | `fps-count`, `scape-scan`, `timeline-scan`, `library-shelf`, `calendar-scan`, `calendar-patch`, `calendar-days`, `plat-scan`, `plat-trash`, `metro-scan`, `space-scan`, `space-patch` | Die View bleibt für immer bei „liest …“. |
| Suche | `search`, `search-recheck` | Die Suche läuft scheinbar endlos bzw. bleibt veraltet. |
| Hintergrund der Liste | `watch-stat`, `disk-space`, `deep-recheck`, `folder-sizes`, `link-target` | Ein Wert fehlt oder bleibt veraltet. |
| Hintergrund der App | `locations`, `shells`, `rsync-find`, `update-cleanup`, `zip-drag-clean` | Eine Liste bleibt leer, oder Aufräumen fällt aus. |
| Dienste | `update-check`, `remote-edits` | Updates werden nicht geprüft bzw. bearbeitete Server-Dateien nicht zurückgeschrieben. |

Außerhalb der App starten die unteren Crates eigene Threads (über `worker` geht das nicht, die Crates liegen
darunter). Drei davon verwerfen den Fehler: der Reaper des Remote-Hubs (`remote-idle`), `temp-sweep` und der
Watchdog beim Beenden. Beim Reaper ist das ein echter Fehler: `state.reaper = true` wird auch gesetzt, wenn der
Thread nicht startet. Ungenutzte Verbindungen werden dann nie geschlossen, und es gibt keinen zweiten Versuch.

Zur Frage „Pool statt Threads“: Ein Pool mit fester Größe löst das Problem eines hängenden Laufwerks nicht, er macht
es schlimmer. Hängen alle Pool-Threads in `read_dir` auf demselben Netzlaufwerk, wartet auch die Arbeit für die
lokale Platte. Blockierendes I/O auf eigenen Threads ist also richtig. Begrenzt werden muss die Zahl der Threads,
die **auf dasselbe Laufwerk** warten. Icons und Thumbnails haben schon einen Pool mit Generationen, die
Ordnerbäume (`tree::scan`) und das Lesen der Metadaten unter Linux eigene rayon-Pools. Das bleibt.

### W1 Jeder Thread-Start hat eine Folge

Neue Funktion in `worker`:

- `detach(name, job) -> bool` für Hintergrundarbeit, bei der eine Meldung an den Nutzer nur stören würde: Ein
  Fehler kommt nur ins Log (`trace::log`), Rückgabe wie bei `spawn`.

Die 37 Stellen werden nach der Tabelle oben umgestellt:

- **Nutzeraktionen:** `worker::spawn`. Der Nutzer erfährt, dass die Aktion nicht ging.
- **Scans der Views und die Suche:** `worker::spawn`, und bei `false` endet der Zustand „liest …“. Die View zeigt
  dann ihren leeren Zustand, die Suche gilt als beendet. Jede View hat dafür schon einen Weg, das Ergebnis
  abzulegen. Wo ein Scan nur über den Kanal endet, schickt der Aufrufer selbst die leere Nachricht.
- **Hintergrund der Liste und der App:** `worker::detach`.
- **Dienste** (`update-check`, `remote-edits`): Der Fehler wird ins Log geschrieben (`service` bleibt
  `io::Result`). Für `remote-edits` zusätzlich eine Meldung an den Nutzer, weil sonst Änderungen an
  Server-Dateien verloren gehen.

Danach gilt die Regel im `//!` des Moduls: `start` und `service` nur, wo der Aufrufer den `JoinHandle` braucht oder
den Fehler selbst behandelt. `let _ =` vor einem Thread-Start gibt es nicht mehr. Prüfen mit
`grep -rn 'let _ = .*worker::' crates` (leer).

Außerhalb der App:

- `filemar-remote` `pool`: `state.reaper` wird erst gesetzt, wenn der Reaper gestartet ist. Sonst wird es beim
  nächsten Verbinden wieder versucht, und der Fehler kommt über den Failure-Ausgang ins Log.
- `temp-sweep` und `exit-watchdog`: Die Fehler kommen ins Log. Sonst ändert sich nichts, beide sind „best effort“.

### W2 Eine Spur pro Laufwerk für die Arbeit beim Navigieren

Neuer Baustein in `worker`: `Lanes<K>`, ein Satz Spuren mit einem Schlüssel `K`. Pro Schlüssel läuft höchstens ein
Thread, und höchstens eine Aufgabe wartet. Eine neue Aufgabe ersetzt die wartende („die neueste gewinnt“). Endet der
laufende Thread, startet die wartende auf einem neuen Thread. Hängt ein Thread, kommen für diesen Schlüssel keine
weiteren Threads hinzu, und die Zahl der Threads bleibt durch die Zahl der Laufwerke begrenzt.

Schlüssel ist das Laufwerk: `DriveKey` aus `filemar-fs` (`transfer::job_queue`, heute `pub(crate)`) wird öffentlich,
zusammen mit `drive_key(path, mounts, case)`. Die Einhängepunkte kommen aus der Discovery der App, wie bei der
Job-Queue.

Genutzt von:

| Arbeit | Schlüssel | Hinweis |
|---|---|---|
| `disk-space` | Laufwerk | Die neueste Anfrage gewinnt, ältere sind wertlos. |
| `watch-stat` | Laufwerk und Ordner | Wartende Namen werden zusammengelegt statt ersetzt (eine eigene Merge-Funktion der Spur). |
| `folder-sizes` | Laufwerk | Der Lauf hat einen `Control`. Eine neue Aufgabe bricht die laufende ab, bevor sie wartet. |
| `list-folder` (`Loader`) | Laufwerk und Liste | Siehe unten. |

**`list-folder`** braucht eine Sonderregel. Wer von einem hängenden Ordner auf ein anderes Laufwerk wechselt, muss
sofort weiterkommen. Das klappt, weil der Schlüssel ein anderer ist. Wer zum hängenden Laufwerk zurückkehrt,
bekommt keinen weiteren Thread, die Liste zeigt „liest …“ und wartet. Hängt der Lauf länger als eine Frist, zeigt
die Liste die Meldung „Das Laufwerk antwortet nicht“ (neue ID) statt eines leeren Ordners. Kommt das Ergebnis später
doch, ersetzt es die Meldung.

Die Frist ist eine Einstellung, nur in `settings.toml`:

- Schlüssel `drive_timeout_secs` in der Gruppe `list` (`ListPrefs`), Default `30`.
- Typ `DriveTimeout` mit Wertebereich 1 bis 600 s. Werte außerhalb werden beim Lesen auf die Grenze gesetzt.
- Die Liste liest die Frist beim Start jedes Lesevorgangs aus dem `SettingsStore`. Eine Änderung der Datei gilt also
  ab dem nächsten Lesen.

Die Spuren sind ein Global der App (GPUI-Global `WorkerLanes`) und werden in `app_state::startup` angelegt.

### W3 Sichtbarkeit

- `trace` zählt die laufenden Worker-Threads pro Name (Zähler beim Start, Rückgang am Ende über einen Guard im Thread).
- Mit `FILEMAR_TRACE` landen die Zahlen beim Beenden im Trace. Damit lässt sich prüfen, ob W2 hängende Threads
  wirklich begrenzt, z. B. mit einem per `iptables` blockierten SMB- oder SFTP-Server.

---

## Teil G: Globaler Zustand

### Ausgangslage

Gefunden mit `grep -rnE 'static [A-Z_]+:|thread_local!|impl (gpui::)?Global for'`, ohne Konstanten und Tabellen:

| Gruppe | Beispiele | Bewertung |
|---|---|---|
| Sprache | `filemar-i18n` `CURRENT` (`AtomicU8`), über 1000 Aufrufe von `t(…)` | **bleibt.** Prozessweit wie gettext. Ein Kontext-Parameter in jedem Aufruf wäre unverhältnismäßig. |
| Datumsformat | `filemar-fs` `listing::datetime::CURRENT` (`RwLock`), 13 Leser (App, `ui-base::format`, fünf Views) | **ändern** (G1). Darstellung im Domänen-Crate, und es muss zusammen mit der Sprache gesetzt werden. |
| View-Registry | `filemar-view` `REGISTRY` (`OnceLock`, `install`), 25 Leser in der App, 2 in `filemar-view` | **ändern** (G2). Panik vor `install`, und die App hat die Registry ohnehin als `static VIEWS`. |
| System-Akzent | `filemar-ui-base` `palettes::SYSTEM_ACCENT` (`OnceLock`) | **ändern** (G3). Nur einmal setzbar, eine Änderung des Akzents zur Laufzeit wird nie sichtbar. |
| Remote-Hub | `filemar-remote` `HUB` (`LazyLock`), Agent und Repaint werden erst beim Start nachgereicht | **teilweise ändern** (G4). Der Pool bleibt prozessweit, aber Aufbau und Reaper werden ausdrücklich. |
| Caches | Archiv-Indizes (4 Einträge), `archive::REAL_FOLDERS`, `prefetch::PREFETCHED`, `compared::REGISTRY`, MIME-Datenbank, Thumbnailer, Icon-Thema | **bleiben.** Sie sind prozessweit richtig. Nur die Größe wird geprüft (G5). |
| Einmal beim Start gesetzt | `UI_FONT`, `mono::FAMILY`, `trace::TRACE`, `notice::SENDER`, `failure::Outlets`, Temp-Ordner | **bleiben,** jeweils mit einem Setter, der beim Start aufgerufen wird (G6). |
| GPUI-Globals | etwa 25 (`SettingsStore`, `SessionStore`, `Discovery`, `Keymap`, `Icons`, `Operations`, `Windows`, …) | **bleiben.** Das ist GPUIs Mechanismus für App-Zustand. Die Reihenfolge wird geprüft (G6). |
| Thread-lokal | Textcache, Animation, Fokus, Dir-Puffer, COM-Init | **bleiben.** UI-Thread bzw. Puffer pro Thread. |

Ziel ist also nicht „keine Globals“. Ziel ist, dass jeder globale Zustand einen benannten Besitzer, genau einen
Setter und einen kurzen Kommentar hat, warum er global ist. Wo der Zustand sich leicht durchreichen lässt, wird er
durchgereicht.

### G1 Datumsformat in die Darstellungsschicht

- Der globale Zustand `CURRENT` und `set_format`/`current` ziehen von `filemar-fs` `listing::datetime` nach
  `filemar-ui-base` `format`. Im Domänen-Crate liest heute niemand `current()`, nur App, `ui-base` und Views.
- `DateSettings` und `DateStyle` bleiben in `filemar-fs`, weil `filemar-core` sie in den Einstellungen speichert,
  ebenso `day_start`/`local_day_start` (Filter und Gruppen nutzen sie). Auch der Typ `DateFormat` (Bauen aus
  `DateSettings` und Sprache, `write`, `write_date`) bleibt dort: Das UI-freie Timeline-Modell
  (`filemar-view-timeline` `model::calendar`) bekommt ihn als Parameter und darf `ui-base` nicht nutzen. Es zieht
  also nur der prozessweite Wert um, nicht der Typ.
- Sprache und Datumsformat setzt eine einzige Funktion `ui_base::format::apply_locale(settings, system_language)`.
  Sie ersetzt `apply_language` aus `app_state::startup`. Der Follower in `startup` ruft sie bei jeder Änderung der
  Einstellungen auf.
- Die Views lesen das Format über `ViewCx` (`vcx.date_format()`), nicht mehr über `filemar_fs::listing::date_format()`.
  Stellen ohne `vcx` nehmen die Funktion aus `ui-base`.

### G2 View-Registry ohne `OnceLock`

- `ViewSlots` merkt sich die Registry, die `ViewSlots::new(registry)` schon bekommt (`registry: &'static
  ViewRegistry`). `get` und `get_mut` brauchen damit kein `registry()` mehr.
- Die App liest ihre `static VIEWS` direkt über eine Funktion `app::views::registry()`.
- `filemar_view::registry::{install, registry, REGISTRY}` entfallen. Ein Zugriff vor dem Start kann damit nicht
  mehr in Panik enden.

### G3 System-Akzent änderbar und am App-Kontext

- `SYSTEM_ACCENT` wird ein GPUI-Global `SystemAccent([Palette; 2])` im Theme von `filemar-ui-base`.
- `palettes::light`/`dark` bekommen `cx: &App` und lesen das Global, sonst die Konstanten. Aufrufer: `theme::current`,
  `prefs::theme_card`. `ListCore` nimmt für seinen Startwert die Konstante `Palette::LIGHT`.
- `load_system_accent` setzt das Global bei jedem Aufruf neu, nicht nur beim ersten. Den Akzent zur Laufzeit
  nachzuladen (Windows meldet `WM_SETTINGCHANGE`) ist damit möglich, gehört aber nicht zu diesem Schritt.

### G4 Remote-Hub ausdrücklich aufbauen

- Heute baut der erste Zugriff auf `hub()` den Hub mit `Env::system()`. Agent und Repaint-Listener setzt
  `startup::connect_remote` erst danach. Eine Verbindung vor diesem Schritt hätte keinen Agent.
- Neu: `filemar_remote::install(HubConfig { env, agent, on_change })` beim Start, an derselben Stelle wie heute
  `connect_remote`. `hub()` ohne vorheriges `install` liefert einen Hub ohne Agent und ohne Listener, so wie heute,
  dokumentiert und mit `debug_assert` in Debug-Builds.
- Der Reaper startet in `install` (mit W1: Fehler ins Log, beim ersten Verbinden ein zweiter Versuch).

### G5 Caches begrenzen

Für jeden prozessweiten Cache prüfen, ob er eine Obergrenze hat:

- Archiv-Indizes: 4 Einträge.
- `archive::REAL_FOLDERS` in der App: Ordner, die wie Archive heißen. Bisher gibt es keine Grenze. Neu ist sie eine
  Einstellung, nur in `settings.toml`:
  - Schlüssel `max_learned_folders` in der Gruppe `list` (`ListPrefs`), Default `4096`.
  - Typ `LearnedFolders` mit Wertebereich 64 bis 1.000.000.
  - Ist die Grenze erreicht, gehen die ältesten Einträge. Dafür wird das `HashSet` zu einer Menge mit
    Einfügereihenfolge: `HashSet` plus `VecDeque`, ohne neue Abhängigkeit.
    Ein vergessener Ordner wird beim nächsten Besuch einfach neu geprüft.
  - Der Lesevorgang (`Loader`) bekommt die Grenze beim Start aus dem `SettingsStore` und gibt sie an
    `archive::learn`/`note_folder` weiter. So braucht der Cache keinen weiteren globalen Wert.
- `compared::REGISTRY` entfernt tote `Weak`-Einträge bei jedem Eintragen und ist damit durch die lebenden
  Vergleiche begrenzt. Es bleibt, wie es ist, nur der Kommentar wird ergänzt.
- `prefetch::PREFETCHED`: Die Grenze aus dem Code ablesen. Fehlt sie, eine einführen.

Jeder Cache bekommt im Doc-Kommentar seine Grenze und den Grund, warum er prozessweit ist.

### G6 Startreihenfolge sichtbar

- `app_state::startup::install` ist die einzige Stelle, die prozessweiten Zustand setzt: Sprache und Datumsformat
  (G1), Remote-Hub (G4), `UI_FONT`, Monospace-Familie, Notice-Kanal, Failure-Ausgänge, `Source` des Themes und
  alle GPUI-Globals der App. Was heute woanders gesetzt wird (z. B. `load_system_accent` in `main`), wird von dort
  aufgerufen.
- Jedes `impl Global for X` wird geprüft. Entweder setzt `startup` es, oder es entsteht bei Bedarf über
  `default_global` (dann leitet `X` `Default` ab). Ein `cx.global::<X>()`, das vor dem Setzen in Panik enden könnte,
  wird zu `try_global` oder verschwindet.
- Jeder verbleibende `static` mit Zustand bekommt einen Kommentar in einer Zeile: wer ihn setzt und warum er global
  ist.

---

## Reihenfolge

W1 → G2 → G3 → G1 → G4 → G5 → W2 → W3 → G6.

W1 ist mechanisch und behebt die echten Fehler (Views, die endlos lesen, und der Reaper). G2 und G3 sind klein und
in sich geschlossen. G1 und G4 ändern Schnittstellen zwischen Crates. W2 ist der größte Eingriff und braucht für die
Prüfung ein hängendes Laufwerk. G6 kommt zuletzt, wenn die übrigen Setter an ihrem Platz sind.

Nach dem letzten Schritt: Im Review die Punkte 12 und 13 mit **Stand** ergänzen und diesen Plan löschen.

## Entscheidungen

- **W2:** Die Spuren pro Laufwerk werden umgesetzt.
- **W2:** Die Frist bis „Das Laufwerk antwortet nicht“ steht in `settings.toml` (`drive_timeout_secs`, Default 30 s),
  ohne Platz in den Einstellungsdialogen.
- **G1:** Das Datumsformat zieht von `filemar-fs` nach `filemar-ui-base`.
- **G5:** Die Grenze für `REAL_FOLDERS` steht in `settings.toml` (`max_learned_folders`, Default 4096), ohne Platz
  in den Einstellungsdialogen.

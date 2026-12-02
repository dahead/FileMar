# Plan: Kleinere Punkte des Code-Reviews beheben

Status: **final**. Die Entscheidungen vom 2026-12-02 sind eingearbeitet.

Dieser Plan behandelt die Punkte, die das Review vom 2026-12-02 als „Kleiner“ einstuft: Seiteneffekte in `Drop`,
verschwiegene Lesefehler, uneinheitliches Poisoning, `Box::leak` und die 64er-Grenze der Views sowie einige
Kleinigkeiten (Passwörter, verschlüsselte SSH-Keys, Punkttypen in `scape`, Kopie-Literale). Die Schichtverletzung aus
derselben Liste ist schon behoben.

Rahmen für alle Schritte:

- Kein gespeichertes Format ändert sich (`settings.toml`, `session.json`, IPC), es gibt keine Migration.
- Es werden keine `#[test]`s geschrieben.
- Neue UI-Texte sind Message-IDs mit Einträgen in `en.po` und `de.po` (`filemar-i18n update`, dann `check`).
- Jeder Schritt baut für sich, ist sauber in `cargo clippy --workspace` und `cargo fmt` und wird ein eigener Commit.
- Schritte mit Windows-Code werden zusätzlich mit
  `cargo clippy -p filemar-platform --target x86_64-pc-windows-gnu` geprüft (das Target ist installiert). Falls das
  an Abhängigkeiten scheitert, wird der Windows-Teil nur gelesen, und der Commit nennt das.

---

## Schritte

### K1 Poisoning einheitlich

Ausgangslage: Fast überall steht `lock().unwrap_or_else(PoisonError::into_inner)`, aber vier Stellen nutzen
`.lock().unwrap()` und brechen nach einer Panik in einem anderen Thread selbst ab:

- `filemar-platform` `linux/mime.rs` (zwei Stellen, Cache der MIME-Kommentare)
- `filemar-platform` `windows/tray.rs` (zwei Stellen, Tooltip)

Änderung: Diese vier Stellen auf `unwrap_or_else(PoisonError::into_inner)` umstellen. In beiden Fällen ist der
Inhalt nach einer Panik weiter gültig (ein Cache und ein Text).

Prüfen: `grep -rn 'lock().unwrap()\|read().unwrap()\|write().unwrap()' crates` findet danach nichts mehr.

### K2 Views: keine 64er-Grenze, begrenztes Interning

**`ViewSlots.left`** (`filemar-view` `registry`): Die Bitmaske `u64` erlaubt nur 64 Views. Bei mehr Views würde
`1 << old` überlaufen.

- `left` wird `Vec<bool>` mit einem Eintrag pro Registry-Position, angelegt in `ViewSlots::new` wie `slots`.
- `mark_left(old, new)` setzt `left[old]` und löscht `left[new]`. `take_left()` liefert die gesetzten Positionen und
  löscht sie.

**`ModeId::intern`** (`filemar-core` `kinds`): Jede unbekannte Mode-ID aus einer Datei wird per `Box::leak` für
immer behalten. Normal sind das wenige, aber eine kaputte oder fremde `settings.toml` mit vielen Ordneransichten
kann beliebig viele erzeugen.

- Höchstzahl für unbekannte IDs: `MAX_INTERNED = 64`. Ist sie erreicht, wird eine weitere unbekannte ID zu
  `ModeId::DETAILS`, also das, was eine unbekannte View ohnehin anzeigt.
- Der Doc-Kommentar nennt die Grenze und begründet, warum `Box::leak` bleibt: `ModeId` ist `Copy` und wird als
  `&'static str` mit den Konstanten der Views verglichen.

**`registry::empty_of`** bleibt, wie es ist. Hier wird je View-Typ und Thread genau ein Zustand geleakt (die Views
leben auf dem UI-Thread, also höchstens so viele wie es Views gibt). Eine Referenz aus einem `thread_local!` heraus
geht ohne Leak nicht. Der Doc-Kommentar sagt das ausdrücklich.

### K3 Kein Löschen übers Netz in `Drop`

Ausgangslage: `VfsWriter` hat `finish` und `abort`, aber `abort` ist bei `Upload` (Server) und `LocalWriter` leer.
Aufgeräumt wird in `Drop`: `Upload::drop` löscht die halbe Datei auf dem Server. Das ist ein blockierender
Netzaufruf in `Drop`, und er läuft auch beim Abwickeln einer Panik. Die Kopier-Engine verlässt sich darauf: `stream`
im `copier` endet bei Fehler oder Abbruch mit `?` und lässt den Writer fallen.

Änderung:

- `Upload::abort` und `LocalWriter::abort` entfernen die halbe Datei selbst.
- `Upload::drop` löscht nichts mehr. Wurde der Writer weder beendet noch abgebrochen (nur bei einer Panik), bleibt
  die halbe Datei auf dem Server liegen. Der Doc-Kommentar des Typs sagt das. `LocalWriter::drop` darf lokal
  weiter aufräumen, weil das schnell ist und nicht übers Netz geht.
- Der Vertrag von `VfsWriter` wird: Jeder Writer endet mit genau einem `finish` oder `abort`.
- Aufrufer anpassen:
  - `copier::stream`: Die Schleife läuft in einer inneren Funktion oder Closure, und je nach Ergebnis folgt
    `finish` oder `abort`.
  - `server::items` (Zeile mit `write_all(...).and_then(|()| file.finish())`): Bei einem Fehler in `write_all` wird
    `abort` aufgerufen.
  - Alle weiteren Aufrufer von `Vfs::create` werden mit `grep -rn '\.create(' crates/filemar-fs crates/filemar`
    gesucht und genauso umgestellt.

### K4 Windows-`Stream`: Warten auf den Client nicht in `Drop`

Ausgangslage: `Drop for Stream` (`filemar-platform` `windows/local_socket.rs`) liest auf der Serverseite, bis der
Client auflegt, höchstens `DRAIN_TIMEOUT` lang. Damit geht keine Antwort verloren, aber ein `drop` blockiert.

Änderung:

- `Stream::finish(&self)` macht dieses Warten auf beiden Plattformen. Unter Windows ist es der Code aus `Drop`, unter
  Linux reicht `shutdown(Write)` oder nichts, falls die Linux-Seite das nicht braucht. Das wird beim Umsetzen
  geprüft.
- `socket_serve::serve` ruft `conn.finish()` nach `handle(&conn)` auf. Weitere Server-Streams außerhalb von `serve`
  werden gesucht (`grep -rn 'accept()' crates/filemar-platform`).
- `Drop for Stream` schließt nur noch.

### K5 Watchdog beim Beenden: kein Erfolgs-Code

Ausgangslage: `ExitWatch` (`filemar-ui-base` `trace`) beendet den Prozess nach 4 s mit `exit(0)`, wenn das Beenden
hängt. Für Aufrufer sieht das aus wie ein normales Ende.

Änderung:

- Eigener Exit-Code `3` als Konstante `WATCHDOG_EXIT_CODE`, dokumentiert am Typ. In `exit.log` steht der
  Grund schon.
- Vorher prüfen, dass niemand den Exit-Code von filemar auswertet: Neustart nach Update, Single-Instance-Weitergabe,
  `.desktop`- und Installer-Skripte in `assets/` und im `Makefile`.

Das `Drop` von `ExitWatch` setzt nur ein Flag und schreibt höchstens eine Logzeile. Das bleibt.

### K6 Lesefehler nicht verschweigen

Ausgangslage, nach Stelle:

| Stelle | Heute | Folge |
|---|---|---|
| `LocalFs::list` (`vfs::local`) | `read_dir(dir)?.filter_map(Result::ok)` | Kopieren und Verschieben übergehen unlesbare Einträge ohne Fehler. Verschieben bleibt sicher, die Quelle bleibt stehen. |
| `LocalFs::list_paths` | ebenso | Laut Vertrag erlaubt („may be left out“), betroffen sind Aufrufer wie die Summen vor dem Kopieren. |
| `archive::walk` | Einträge mit Fehler fallen weg | Das Archiv ist ohne Meldung unvollständig. Ganze Ordner, die nicht lesbar sind, meldet es schon über `skip`. |
| `search::walk` | `let _ = reader.read_dir(...)` | Die Suche übergeht unlesbare Ordner ohne Hinweis. |
| `usage::folder_sizes::compute` | `let _ = reader.read_dir(...)` | Die Ordnergröße ist zu klein, ohne dass man es sieht. |
| `usage::disk_usage::scan` | `let _ = reader.read_dir(...)` | Ebenso für die Speicherbelegung. |
| `transfer::discard::measure` | `filter_map(Result::ok)` | Die Abschätzung vor dem Papierkorb ist zu klein. Harmlos, es ist eine Schätzung, und `complete` deckt nur den Abbruch ab. |

Änderung:

1. **`LocalFs::list`:** Ein fehlerhafter Eintrag geht als `visit(dir, Err(e))` an den Aufrufer. Den Namen kennt man
   dann nicht, also steht der Ordner als Pfad. Die Kopier-Engine meldet das schon heute als `OpError`, so wird ein
   Kopieren mit unlesbaren Einträgen als unvollständig gemeldet.
2. **`LocalFs::list_paths`:** bleibt so, wie der Vertrag es erlaubt. Die Aufrufer werden geprüft: Wer damit Mengen
   zählt, die später verglichen werden (Summen, Fortschritt), darf ungenau sein, weil `list` beim eigentlichen
   Kopieren den Fehler meldet.
3. **`archive::walk`:** Ein fehlerhafter Eintrag geht wie ein unlesbarer Ordner über `skip` in die Liste der
   übersprungenen Pfade.
4. **Suche, Ordnergröße, Speicherbelegung:** Jede zählt die Ordner, die sich nicht lesen ließen, und zeigt die
   Zahl in der Oberfläche, wenn sie nicht 0 ist:
   - `search::walk` bekommt einen Rückgabewert (oder einen Zähler im Ergebnis) `unreadable: u64`. Die Suchliste
     zeigt ihn im Status, wenn er nicht 0 ist (neue ID, etwa `search.unreadable_folders` mit Plural über `tn!`).
   - `FolderSize` bekommt `unreadable: u64`. Der Eigenschaften-Dialog zeigt die Größe dann als Mindestwert
     („mindestens …“) und darunter „n Ordner nicht lesbar“ (neue IDs, Plural über `tn!`). `FolderSize` wird nicht
     gespeichert, das Format ist also nicht betroffen.
   - `ScanProgress` bzw. `UsageTree` der Speicherbelegung bekommt denselben Zähler. Der Dialog zeigt ihn mit
     derselben ID wie die Eigenschaften.
5. **`discard::measure`:** bleibt so. Der Doc-Kommentar sagt, dass unlesbare Einträge nicht mitgezählt werden.

Diesen Schritt in zwei Commits teilen: K6a (1 bis 3, `filemar-fs` ohne UI) und K6b (4 mit UI-Texten).

### K7 Passwörter nicht als einfacher `String`

Ausgangslage: Passwörter liegen als `String` im globalen Hub (`pool::State::passwords`), in `ftp::Login` und in
`login::Login.password`. Nach dem Freigeben bleiben sie im Speicher, und `Login` leitet `Debug` ab.

Änderung:

- `zeroize` (steht schon über `russh` in `Cargo.lock`) wird direkte Abhängigkeit von `filemar-remote`.
- Newtype `Secret` in `filemar-remote` (Modul `login`) um `Zeroizing<String>`. `Debug` gibt `"***"` aus, und es gibt
  kein `Display`. Lesen geht nur über `expose(&self) -> &str`.
- `State::passwords: HashMap<Server, Secret>`, `ftp::Login.password: Secret`, `login::Login.password:
  Option<Secret>`. Wo der Dialog den Text übergibt (`filemar` App), entsteht das `Secret` sofort.
- Grenze, im Doc-Kommentar festgehalten: Kopien in `russh`, `suppaftp` und im Textfeld der UI werden davon nicht
  erfasst.

### K8 Verschlüsselte SSH-Keys nicht stillschweigend überspringen

Ausgangslage: `sftp_auth::login` lädt Key-Dateien mit `load_secret_key(file, None)`. Ein Key mit Passphrase scheitert
und wird übersprungen („left to the agent“). Wer keinen Agent nutzt, bekommt nur „Passwort nötig“ und erfährt nicht,
warum sein Key nicht gegriffen hat.

Änderung:

- `login` merkt sich die Keys, die wegen einer Passphrase nicht geladen wurden. Andere Ladefehler bleiben still.
- Scheitert die Anmeldung, nennt die Fehlermeldung diese Keys: neue Variante `Problem::KeyNeedsPassphrase { keys }`
  oder ein Zusatz zu `NeedsPassword`, Text etwa „Der Schlüssel ~/.ssh/id_ed25519 ist mit einer Passphrase geschützt.
  Fügen Sie ihn dem SSH-Agent hinzu (ssh-add).“ (neue ID in `en.po` und `de.po`).

Nicht Teil dieses Plans: eine Abfrage der Passphrase im Verbindungsdialog.

### K9 `scape`: eine Umrechnung statt fünf Kopien

Ausgangslage: `pp(p: P2) -> gpui::Point<Pixels>` steht fünfmal in `filemar-view-scape` (`paint`, `cones`, `map`,
`shadow`, `ground`). `P2 = [f32; 2]` lebt im UI-freien `model` (Projektion), daneben gibt es `V2` aus
`filemar-ui-base::geom`.

Änderung:

- `P2` bleibt im Modell. Dort darf kein GPUI hinein, und `V2` liegt in der UI-Basis neben GPUI-Umrechnungen.
- Ein einziges `pub(crate) fn pp` in einem kleinen Modul außerhalb von `model` (z. B. `scape::screen`), das die fünf
  Kopien ersetzt. Nimmt eine Stelle ein `P2` nur, um daraus ein `V2` zu bauen (`bounding` in `paint`), bekommt sie
  einen gemeinsamen Helfer `v2_of(P2) -> V2` im selben Modul.

### K10 Kopie-Kennzeichen ohne Literale in der Domänenlogik

Ausgangslage: `compare::files::keep::has_copy_mark` prüft fest „copy of “, „kopie von “, „copy“, „kopie“ und das
Kennzeichen der aktuellen Sprache (`CopyMark::current()`). `listing::stack::MARKS` hat dieselben Wörter noch einmal
in einer eigenen Liste.

Änderung:

- In `path::naming` eine benannte Tabelle der bekannten fremden Kopie-Kennzeichen (`FOREIGN_COPY_PREFIXES`:
  „copy of“, „kopie von“; `FOREIGN_COPY_WORDS`: „copy“, „kopie“), mit Doc-Kommentar: So benennen Windows, macOS und
  Dateimanager unter Linux Kopien auf Englisch und Deutsch, und filemar erkennt sie unabhängig von der eigenen
  Sprache.
- `CopyMark::all()` liefert die Kennzeichen aller eingebetteten Sprachen (`Language::all()` und
  `Language::text("ops.copy_name")`, beides gibt es schon in `filemar-i18n`). `has_copy_mark` prüft alle Sprachen statt
  nur der aktuellen, so hängt das Ergebnis nicht mehr von der eingestellten Sprache ab.
- `has_copy_mark` und `stack::MARKS` nutzen die Tabelle aus `naming`. `stack` behält seine weiteren Versionswörter
  („final“, „draft“, …).

---

## Reihenfolge

K1 → K2 → K3 → K4 → K5 → K6a → K6b → K7 → K8 → K9 → K10. Die Schritte hängen nicht voneinander ab. Die Reihenfolge
geht vom kleinsten zum größten Eingriff, die zwei Schritte mit neuen UI-Texten (K6b, K8) liegen hinten.

Nach dem letzten Schritt: Im Review den Abschnitt „Kleiner“ mit **Stand** ergänzen und diesen Plan löschen.

## Entscheidungen

- **K2:** Unbekannte Mode-IDs werden bis 64 interniert, darüber hinaus gilt `Details`.
- **K5:** Der Watchdog beendet mit Exit-Code `3`.
- **K6b:** Suche, Ordnergröße und Speicherbelegung zeigen die Zahl unlesbarer Ordner in der Oberfläche.
- **K8:** Nur der Hinweis auf `ssh-add`, keine Abfrage der Passphrase.

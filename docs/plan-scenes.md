# Plan: `filemar-scenes` auflösen

Status: **Entwurf**.

## Ausgangslage

`filemar-scenes` enthält die UI-freien Modelle der acht Spezial-Views (≈ 7400 Zeilen): Layout, Regeln, Physik,
Scans und die Einstellungs-Records. Der Grund für die eigene Crate war, dass `filemar-core` die Einstellungs- und
Session-Typen der Views einbetten musste, ohne von UI-Crates abzuhängen. Das ist vorbei: Die Einstellungen der Views
liegen untypisiert in `ViewSections`, und seit dem Entfernen von `Session::plat_kinds` hängt `filemar-core` nicht mehr
von `filemar-scenes` ab.

| Modul | Zeilen | Genutzt von |
|---|---|---|
| `scape` | 2811 | `filemar-view-scape`; **geteilt**: `scan` (`Tree`, `Node`, `NodeKind`, `Limits`, `NONE`) und `FileClass` |
| `plat` | 1149 | `filemar-view-plat`; **geteilt**: `Measured`, `measure_discard`, `discard_room` (Wegwerfen in den Papierkorb) |
| `fps` | 1119 | `filemar-view-fps`; **geteilt**: `KEYS` (Tastennamen für die Tastenbelegung, auch im Platformer) |
| `calendar` | 696 | nur `filemar-view-calendar` |
| `timeline` | 560 | nur `filemar-view-timeline` |
| `space` | 479 | nur `filemar-view-space` (nutzt intern `FileClass`) |
| `metro` | 453 | nur `filemar-view-metro` (nutzt intern `scan`) |
| `library` | 147 | nur `filemar-view-library` (nutzt intern `FileClass`) |

Wer die geteilten Teile nutzt:

| Teil | Nutzer |
|---|---|
| `scape::FileClass` | `filemar-view` (`art`, `class_color`), calendar, fps, library, plat, space, timeline |
| `scape::scan` und `Tree` | `filemar-view` (`node_tags`), fps, metro, plat, timeline |
| `plat::Measured` | `filemar-view` (`view_cx`), `filemar` (`app::delete`, `list::events`), plat |
| `fps::KEYS` | plat |

Die Vektormathematik von `scape` (`Vec3`, `Projector`, `Daylight` …) nutzt nur `filemar-view-scape`.

## Ziel

`filemar-scenes` verschwindet. Jedes Modell liegt in der Crate seiner View; die geteilten Teile liegen in der
Schicht, zu der sie gehören. Kein Verhalten ändert sich, kein gespeichertes Format ändert sich.

| Teil | Neu | Warum dort |
|---|---|---|
| `scape::scan`, `Tree`, `Node`, `NodeKind`, `Limits`, `NONE`, `NameSpan` | `filemar-fs::tree` | Liest einen Ordnerbaum mit Grenzen auf Workern: reine Dateisystem-Domäne (nutzt nur `filemar-fs` und `rayon`, beides schon dort) |
| `scape::FileClass` | `filemar-fs::tree::class` | `Node` trägt die Klasse; Einordnung nach Endung, ohne UI |
| `plat::discard` (`Measured`, `measure`, `room`) | `filemar-fs::transfer::discard` | Misst Pfade vor dem Papierkorb, nutzt nur `filemar_fs::control` |
| `fps::KEYS` | `filemar-ui-base::keys` | Liste der GPUI-Tastennamen, die Einstellungsdialoge anbieten |
| Modell von View *x* | `filemar-view-x::model` | Nur diese View nutzt es |

Damit importiert `filemar-view` keine view-spezifischen Typen mehr (`plat::Measured`, `scape::FileClass`, `Tree`).

Nachteil: Modell-Tests einer View kompilieren künftig mit GPUI. Tests gibt es dort heute keine.

---

## Schritte

Jeder Schritt baut für sich und ist ein Commit. Die Moves sind mechanisch: Dateien verschieben, `crate::`- und
`filemar_scenes::`-Pfade umschreiben, `pub` auf `pub(crate)` senken, wo nur noch die eigene Crate liest.

### S1 Geteilte Teile in ihre Schicht

- `scape/scan.rs` und `scape/class.rs` → `filemar-fs` (`tree`, `tree::class`). `FileClass` bekommt einen neuen
  Modul-Kommentar (heute: „File classes of the landscape view“).
- `plat/discard.rs` → `filemar-fs::transfer::discard`.
- `fps::KEYS` → `filemar-ui-base::keys`.
- Alle Aufrufer direkt umstellen, keine Re-Exports in `filemar-scenes` lassen. Intern nutzen `metro`, `space` und
  `library` die neuen Pfade.

### S2 Modelle in die View-Crates

Ein Commit pro View, kleine zuerst: library, space, metro, timeline, calendar, fps, plat, scape.

- `filemar-scenes/src/<x>` → `filemar-view-<x>/src/model/` (bei `library` eine Datei `model.rs`).
- Fehlende Abhängigkeiten ergänzen: `serde` für die Einstellungs-Records bei fps und plat, `chrono` bei plat,
  timeline und scape.
- Doc-Kommentare berichtigen, die das Modell „core `scape::scan`“, „core `plat::kind`“ usw. nennen (27 Stellen); sie
  sind schon heute falsch, das Modell liegt nicht in core.

### S3 Crate löschen

- `crates/filemar-scenes` löschen, den Eintrag in `[workspace.dependencies]` und alle `filemar-scenes.workspace =
  true` entfernen.
- In `CLAUDE.md` die Zeile zu `filemar-scenes` streichen und bei `filemar-view-*` ergänzen, dass jede View-Crate ihr
  UI-freies Modell in `model` hält.
- `docs/review.md`: Die Schichtverletzung (generisches View-Framework importiert view-spezifische Typen) als behoben
  nachtragen.

## Prüfung

Nach jedem Schritt: `cargo build --workspace`, `cargo clippy --workspace`, `cargo fmt --check`,
`cargo run -p filemar-i18n -- check`.

Am Ende von Hand im headless sway mit `FILEMAR_CONFIG_DIR=<tmp>`: jede der acht Views einmal öffnen; im Platformer
eine Datei wegwerfen (Rückfrage bei großen Mengen); in Metro, Timeline, FPS und Platformer einen Ordnerbaum scannen
lassen.

## Nicht im Plan

- Ein gemeinsames HUD- und Panel-Kit für fps und plat (doppelter Code in `labels`, `hud`, `panels`, `theme`).
- Die zwei Punkttypen (`P2` neben `V2`) und das fünfmal kopierte `pp()` in `scape`.

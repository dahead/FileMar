# Plan: `Settings` ordnen

Plan für Review-Punkt 5 (`Settings` als God Struct). Status: **freigegeben**, Datei bleibt flach.

## Ausgangslage

- `Settings` (`filemar-core::settings::record`) hat 62 flache `pub`-Felder. Sie mischen Präferenzen, UI-Layout
  (`preview_width`, `shelf_height`, `sidebar_zoom`), Updater, Terminal, Cloud und Keymap.
- `update_url` ist eine Liste, die als Text mit `;` gespeichert ist. Zerlegt wird er erst im Update-Check
  (`update::split_sources`).
- Wertebereiche gelten nur nach `normalized()` beim Laden. Wer später `s.scroll_lines = 50` schreibt, umgeht sie.
- `session::TabState` trägt Laufzeitzustand, der nie gespeichert wird (`#[serde(skip)] compare_here`,
  `TerminalState::live`).

## Grundsatz

Die Dateiformate bleiben, und kein Verhalten ändert sich. `settings.toml`, `session.json`, exportierte Settings und
das Format zwischen den Prozessen werden gleich gelesen und dem Wert nach gleich geschrieben. Es braucht keine
Migration, und ein Downgrade liest die Datei weiter.

| Teil | Thema | Wirkung |
|---|---|---|
| 5a | Gruppen statt 62 flacher Felder | Ein Bereich der App bekommt nur seine Gruppe; die Datei bleibt flach (`#[serde(flatten)]`) |
| 5b | Wertebereiche in Typen | Gelten bei jedem Schreiben; `normalized()` schrumpft auf das, was vom Rechner abhängt |
| 5c | Update-Quellen als Liste | Im Speicher `Vec<String>`, in der Datei weiter Text mit `;` |
| 5d | Laufzeitzustand raus aus `TabState` | `compare_here` und die geparkten Shells reisen in `TabBundle` mit |

Reihenfolge: 5a zuerst, weil es die meisten Aufrufer berührt; 5b baut auf den Gruppen auf; 5c und 5d sind
unabhängig.

---

## 5a Gruppen

Die Abschnitts-Kommentare im Struct werden eigene Structs, jedes mit `#[serde(default)]` und eigenem `Default`.
`Settings` leitet `Default` dann ab.

```rust
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    #[serde(flatten)] pub appearance: Appearance,
    #[serde(flatten)] pub list: ListPrefs,
    #[serde(flatten)] pub search: SearchPrefs,
    #[serde(flatten)] pub layout: Layout,
    #[serde(flatten)] pub navigation: NavPrefs,
    #[serde(flatten)] pub windows: WindowPrefs,
    #[serde(flatten)] pub terminal: TerminalPrefs,
    #[serde(flatten)] pub tools: ToolPrefs,
    #[serde(flatten)] pub updates: UpdatePrefs,
    #[serde(skip_serializing_if = "ViewSections::is_empty")]
    pub views: ViewSections,
    pub shortcuts: BTreeMap<String, String>,
}
```

| Gruppe | Felder |
|---|---|
| `appearance` | `theme`, `language`, `reduce_motion`, `dates`, `always_show_menu`, `address_bar`, `fullscreen_show_tabs` |
| `list` | `default_view`, `sort`, `folder_placement`, `group_by`, `alternating_rows`, `columns`, `column_widths`, `icon_sizes`, `large_icon_size`, `scroll_lines`, `show_hidden`, `show_thumbnails`, `saved_views`, `max_folder_views`, `folder_colors`, `tags` |
| `search` | `search_recursive`, `search_new_tab`, `saved_searches`, `compare`, `compare_navigate_together` |
| `layout` | `show_preview`, `preview_width`, `preview_zoom`, `pane_system_previews`, `shelf_pinned`, `shelf_height`, `show_sidebar`, `sidebar_zoom`, `show_status_bar`, `show_command_bar` |
| `navigation` | `favorites`, `hidden_favorites`, `sidebar_sections` |
| `windows` | `restore_tabs`, `single_instance`, `run_in_background`, `confirm_delete_permanently`, `confirm_close_tabs`, `new_tab_position`, `tab_title_full_path`, `ops_panel_auto_close` |
| `terminal` | `default_shell`, `terminal_below`, `custom_shells` |
| `tools` | `custom_commands`, `folder_apps`, `cloud`, `hash_algorithm` |
| `updates` | `check_for_updates`, `update_url` (5c), `skipped_update` |
| oben | `views`, `shortcuts` (eigene Typen; die Schlüssel von `shortcuts` sind Review-Punkt 4) |

- Zugriffe bekommen den Gruppennamen: `s.show_preview` wird `s.layout.show_preview`.
- Die Methoden für Ordneransichten und Icongrößen wandern nach `ListPrefs`.
- `renderer` fällt weg (keine Oberfläche, keine Wirkung). `Settings` ignoriert unbekannte Schlüssel, alte Dateien lesen
  also ohne Fehler.
- Risiko: `#[serde(flatten)]` wird im Projekt sonst nicht verwendet. Vor dem Umbau der Aufrufer prüfen, dass eine
  echte `settings.toml` dem Wert nach gleich gelesen und geschrieben wird, auch auf dem Pfad für unlesbare Werte
  (`lenient::prune`). Die Reihenfolge der Schlüssel in der Datei darf sich ändern.

## 5b Wertebereiche in Typen

Newtypes mit `#[serde(from, into)]` klemmen beim Lesen und bei jeder Änderung; in der Datei stehen dieselben Zahlen
und Listen.

| Typ | Regel | Feld |
|---|---|---|
| `ScrollLines(u32)` | 1–10 | `list.scroll_lines` |
| `PaneZoom(f32)` | `zoom::pane_clamp` | `layout.sidebar_zoom`, `layout.preview_zoom` |
| `Columns(Vec<Column>)` | keine Doppelten, `Name` immer dabei | `list.columns` |
| `IconSizes` | je View `zoom::clamp` | `list.icon_sizes` |
| `LargeIconSize(u32)` | `zoom::clamp(LARGE_ICONS)` | `list.large_icon_size` |

Was beim Laden bleibt: `folder_colors.set_case(case)` (hängt vom Dateisystem ab), `trim_folder_views` (braucht zwei
Schlüssel) und `drop_nameless` (nennt die verworfenen Felder für den Bericht).

## 5c Update-Quellen als Liste

```rust
/// The user's update sources in order, without duplicates; one text separated by `;` in the file.
#[serde(rename = "update_url")]
pub sources: UpdateSources,

#[serde(from = "String", into = "String")]
pub struct UpdateSources(Vec<String>);
```

- `From<String>` ist das heutige `split_sources`, `Into<String>` verbindet mit `"; "`.
- Der Updater bekommt die fertige Liste, der Einstellungsdialog zeigt und liest den Text.
- Sichtbarer Unterschied: Doppelte und leere Einträge verschwinden schon beim Speichern.

## 5d Laufzeitzustand raus aus `TabState`

`compare_here` und `TerminalState::live` gelten nur, wenn ein Tab innerhalb des Prozesses in ein anderes Fenster
wandert. `TabBundle` trägt dafür schon die Vergleichsergebnisse (`#[serde(skip)] results`).

```rust
pub(crate) struct TabBundle {
    pub(crate) tabs: Vec<TabState>,
    pub(crate) groups: Vec<TabGroup>,
    pub(crate) active: usize,
    #[serde(skip)]
    pub(crate) results: Vec<SharedResult>,
    /// What only this process has, one entry per tab (empty after a move to another process).
    #[serde(skip)]
    pub(crate) here: Vec<TabHere>,
}

#[derive(Default)]
pub(crate) struct TabHere {
    /// Its compare result is still in memory.
    pub(crate) compare_here: bool,
    /// Parked shells, one per terminal (0: none).
    pub(crate) parked: Vec<u64>,
}
```

- `TabTerminals::park` gibt die geparkten IDs zurück, `restore` bekommt sie als Argument.
- `tabs_from_states` bekommt `&[TabHere]`; fehlt ein Eintrag, gilt `TabHere::default()`.
- Das Zurücksetzen `live = 0` beim Öffnen einer gespeicherten Tab-Sitzung fällt weg: Ein gespeicherter Tab hat keine
  Laufzeitdaten mehr.

---

## Commits und Prüfung

1. `5a` Group the settings into sections that keep the settings file flat.
2. `5b` Keep the settings' value ranges in their types instead of in normalized().
3. `5c` Hold the update sources as a list that the settings file still writes as text.
4. `5d` Move the tab state that only lives in this process from TabState into TabBundle.

Nach jedem Schritt: `cargo build`, `cargo clippy --workspace`, `cargo run -p filemar-i18n -- check`.

Von Hand mit `FILEMAR_CONFIG_DIR=<tmp>`:

- Echte `settings.toml` kopieren, starten, eine Einstellung ändern; alte und neue Datei dem Wert nach vergleichen.
- Exportieren und wieder importieren.
- `scroll_lines = 50` liest als 10; `theme = "x"` gibt `settings.bad` und einen Bericht, der `theme` nennt.
- Update-Quellen `a; b; a` werden als `a; b` gezeigt und gespeichert.
- Tab mit laufender Shell in ein anderes Fenster ziehen: Die Shell läuft weiter. Eine Vergleichsansicht ziehen: Sie
  bleibt. Eine gespeicherte Tab-Sitzung öffnen: Die Shells starten neu.

## Nicht im Plan

- Die Schlüssel von `shortcuts` (Review-Punkt 4, braucht eine Migration).
- Ein View-Abschnitt in der Session (`ViewHost::change_session`): würde `session.json` ändern.
- `TabState.path` als `String` (bewusst offen laut Review-Punkt 8).
- Getrennte Store-Versionen je Gruppe, damit Fenster nur bei „ihrer“ Änderung neu zeichnen.

## Danach

- Stand in `review.md` unter Punkt 5 nachtragen.

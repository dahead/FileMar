# Plan: Views lesen keine `Settings` mehr

Stand: 2026-12-10.

## Ausgangslage

- Die Views (`filemar-view` und die acht `filemar-view-*`) lesen an 87 Stellen `vcx.host().settings(cx)`, fast immer
  beim Malen, also bei jedem Frame.
- Dahinter stehen nur neun Felder: der eigene Abschnitt der View (`views`, rund 50 Stellen),
  `appearance.reduce_motion` (rund 25 Stellen), `list.folder_colors`, `list.show_thumbnails`, `list.scroll_lines`,
  `list.tags`, `list.show_hidden`, `list.alternating_rows`, `navigation.favorites` und `search.saved_searches`.
- Der eigene Abschnitt kostet bei jedem Lesen einen `Mutex` und einen `Arc`-Klon (`ViewSections::get`).
- Jede View kennt den Aufbau von `Settings`. Wird `Settings` umgebaut, ändern sich alle Views.

## Ziel

- Keine View nennt den Typ `Settings`. Was sie von den allgemeinen Einstellungen braucht, ist ein eigener Wert der
  Views: `ViewPrefs`. Die App baut ihn an genau einer Stelle.
- Eine View erfährt von geänderten Einstellungen durch ein Ereignis und leitet dann einmal ab, was ihr Malen braucht.
  Beim Malen wird nichts abgeleitet und kein Lock genommen.

## Modell

- **`Motion`** (`filemar-ui-base::anim`): wie viel Bewegung der Nutzer will. Gibt die Dauer einer Animation
  (`duration`), ob dekorative Übergänge entfallen (`transitions_off`) und ob mit niedriger Bildrate gemalt wird. Ob
  ohne Grafikkarte gerendert wird, fragt `Motion` erst beim Lesen, weil das erst das erste Fenster feststellt.
- **`ViewPrefs`** (`filemar-view::view_prefs`): ein Wert für alle Views mit `motion`, `thumbnails`, `stripes`,
  `scroll_lines`, `hidden`, `folder_colors`, `tags`, `favorites`, `saved_searches`. Die App hält ihn einmal für den
  ganzen Prozess und baut ihn bei jeder Einstellungsänderung neu.
- **Der eigene Abschnitt** der View bleibt, wie er ist (`Section<T>`, z. B. `FpsSettings`). Die View liest ihn über
  `ViewHost::view_sections` und hält ihn als `Arc<T>`.
- **`ViewHost`**: `prefs(cx)` und `view_sections(cx)` kommen dazu, `settings(cx)` und `settings_version(cx)`
  entfallen am Ende.
- **`ViewLife::settings_changed(vcx, cx)`**: der Hook. Er läuft
  - einmal, wenn der Zustand einer View entsteht,
  - bei jeder Einstellungsänderung für jede View, deren Zustand es gibt (gezeigt oder nicht),
  - bei „Aktualisieren“ (F5 oder das Menü des Tabs) für jede View, deren Zustand es gibt.
- **`Look` je View**: was die View im Hook ableitet und beim Malen durchreicht (Farben der Schilder, Beschriftung
  der Tasten, eigener Abschnitt). Der gemeinsame Teil der First-Person-View und des Platformers liegt in `explore`.

## Schritte

Jeder Schritt baut für sich und wird einzeln committet.

1. **V1 – Fundament:** `Motion`, `ViewPrefs`, `ViewHost::prefs` und `view_sections`, der Hook `settings_changed`
   samt Zustellung (Entstehen, Änderung, F5). Noch keine View umgestellt.
2. **V2 – First-Person-View und Platformer:** `Look` im Hook, die Malfunktionen bekommen ihn; Tastenbelegung und
   eigener Abschnitt aus dem gehaltenen `Arc`.
3. **V3 – Landschaft und Zeitleiste:** `Motion` aus `ViewPrefs`, eigener Abschnitt aus dem Hook.
4. **V4 – Metro, Weltraum, Bibliothek, Kalender und der Finder in `filemar-view`.**
5. **V5 – Abschluss:** `ViewHost::settings` und `settings_version` entfernen; `anim::duration` und
   `anim::transitions_off` mit `&Settings` entfallen, wo sie niemand mehr braucht.
6. **V6 – Die klassischen Views in der App** lesen dieselben Werte aus `ViewPrefs` statt aus `Settings`.

## Bewusst nicht Teil des Plans

- Fenster, Dialoge und Leisten der App lesen `Settings` weiter direkt.
- Das Ereignis kommt bei jeder Einstellungsänderung, auch wenn sich für die Views nichts geändert hat (z. B. Zoom).
  Der Hook ist billig; ein Vergleich „hat sich für Views etwas geändert“ kommt erst, wenn er gebraucht wird.

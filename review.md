# Open findings

Open findings of the code review of 2026-11-12 and of the first Windows run (2026-11-13, VM). Only what is still
open is listed; each point was checked against the code on 2026-11-13. What is fixed is in the git history.

## Windows run (2026-11-13)

- **Eject of a mounted disc image fails:** "Cannot remove F:\: Access is denied. (os error -2147024891)". The lock /
  dismount of the volume needs more rights than a user has for a mounted image; Explorer ejects it.
- **The label of a mounted image is missing** in the navigation pane ("DVD Drive (F:)" instead of "FILEMAR_BD").
- **HRESULTs shown as OS codes** ("os error -2147024894" for a folder that cannot be read, eject): turn every
  `windows::core::Error` into an `io::Error` through `windows/files.rs` `win32_error`.
- **PDF in quick look stays empty** on the VM (Edge's preview handler, `prevhost.exe` and WebView2 start; WARP); not
  investigated.
- Manual checklist texts (`scripts/manual-checks.psd1`): 21 needs other names (two results of the same name stop at
  Explorer's "Replace or Skip"); 28 and 42 say to turn on "Show thumbnails" / "Shell follows folder" first (off by
  default).
- In the settings, Tab walks the page list item by item before it reaches the page's controls.

## Self-test

- The `render` check "A change of the list alone builds no bar" fails on Linux: 5 bars built in 30 frames, one
  `Root` notify during the list-only frames (every bar observes `Root`).
- One release run of three failed the memory budget (own memory 49.5 MB right after the start instead of 14 MB,
  122.8 MB with the 100k virtual folder); the cause was not found.

## Terminal

- Zero-width characters without a precomposed form (combining marks no single character stands for, zero-width
  joiners of emoji sequences) are still dropped. `crates/filemar-core/src/terminal/perform.rs`

## Performance

- Photos larger than 42 megapixels get no own thumbnail (decode budget); a decoder that scales JPEGs while decoding
  would lift that.

## Smaller points

- The drop target wrapper (Windows) relies on OLE's undocumented window property `OleDropTargetInterface` to reach
  GPUI's registered target. Without the property filemar keeps GPUI's target (no virtual files, drops still work).
  The documented way is a complete drop target of filemar's own that feeds GPUI the drop events; only worth it if
  the property ever goes. `crates/filemar-platform/src/windows/dnd/wrap.rs:38`
- The scroll speed slider in the settings reads "1 rows": the slider's unit is one suffix for every value.
  `crates/filemar/src/prefs/files.rs:28`

# Open findings

Open findings of the code review of 2026-11-12 and of the first Windows run (2026-11-13, VM). Only what is still
open is listed; each point was checked against the code on 2026-11-13. What is fixed is in the git history.

## Windows run (2026-11-13)

- **Eject of a mounted disc image fails:** "Cannot remove F:\: Access is denied. (os error -2147024891)". The lock /
  dismount of the volume needs more rights than a user has for a mounted image; Explorer ejects it.
- **The label of a mounted image is missing** in the navigation pane ("DVD Drive (F:)" instead of "FILEMAR_BD").
- **PDF in quick look stays empty** on the VM (Edge's preview handler, `prevhost.exe` and WebView2 start; WARP); not
  investigated.

## Self-test

- The `fileops` check "Copy a folder into itself: an error instead of an endless loop" fails on Linux (headless
  sway, 2026-11-13, four runs of four, also without the gettext change): the job does not end with exactly one error.

- The `render` check "A change of the list alone builds no bar" fails on Linux: 5 bars built in 30 frames, one
  `Root` notify during the list-only frames (every bar observes `Root`).
- One release run of three (2026-11-12, Linux) had 49.5 MB own memory right after the start instead of 14 MB and
  failed the budget with the 100k virtual folder (122.8 MB). Not reproduced in seven runs on 2026-11-13. THP is
  ruled out (filemar turns it off for the process); freed memory that mimalloc had not purged yet made the figures
  vary by up to ~20 MB, and every figure now gives freed memory back first. Should the start figure jump again, it
  is memory still in use.

## Performance

- Photos larger than 42 megapixels get no own thumbnail (decode budget); a decoder that scales JPEGs while decoding
  would lift that.

## Smaller points

- The drop target wrapper (Windows) relies on OLE's undocumented window property `OleDropTargetInterface` to reach
  GPUI's registered target. Without the property filemar keeps GPUI's target (no virtual files, drops still work).
  The documented way is a complete drop target of filemar's own that feeds GPUI the drop events; only worth it if
  the property ever goes. `crates/filemar-platform/src/windows/dnd/wrap.rs:38`

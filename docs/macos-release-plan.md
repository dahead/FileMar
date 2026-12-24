# Plan: a filemar release for macOS

Drafted on 2026-12-24, from reading the code; phases 3 to 9 and 12 are built, but nothing has been started on a Mac yet. The numbers stay fixed.

**Goal:** first an alpha for Apple Silicon, without Apple signing and without automatic updates. All views except Office are meant to work in it.

**State:** filemar has a macOS adapter for a first start; the whole app type-checks for `aarch64-apple-darwin` from Linux. GPUI brings a macOS backend and a Metal renderer, but some of maynard's additions are missing there.

**Decided on 2026-12-24:** Apple Silicon only; no Apple developer account, so no signing with an Apple certificate and no notarization for now; the user's Mac is there for testing; phase 12 comes before the alpha; video uses an installed ffmpeg first.

## Needed first

1. **Tools on the Mac:** Xcode (free, brings the Metal compiler), Rust through `rustup`, and a clone of the repository from GitHub. Building on the Mac itself is the simplest way.

## The views on macOS

- **Normal lists, columns, landscape, metro, timeline, space, calendar, library, music:** they use GPUI's ordinary drawing, so no extra graphics work is expected.
- **First person:** computes its picture itself, which is drawn with crisp pixels; a click captures the mouse for looking around.
- **Platformer:** works from the start, with crisp pixels.
- **Video:** needs a macOS decoder. The first one is ffmpeg, as on Linux, which has to be installed on the Mac; Apple's AVFoundation can follow later.
- **Office** (the 3D office with projects and tasks, menu entry "Office"): the only view built on GPUI's 3D spaces, which Metal does not draw yet. Hidden on macOS until phase 13.

## Phases, one commit or more each

3. **Domain model (built):** `Os` has a macOS variant with its examples and rsync hint. `PathStyle::Unix` holds for macOS as it is, and until phase 11 brings a package kind of its own, macOS releases are announced as a ZIP. File names compare without case by default, though APFS can also be case-sensitive.
4. **Shared Unix code (built):** `unix/` in `filemar-platform` holds what Linux and macOS have in common: PTY, local sockets, temporary folder, copying with permissions and attributes, file details, child processes, downloads, SSH agent and ffmpeg. It type-checks for `aarch64-apple-darwin`. Tags stay in `linux/`, as the Finder keeps its tags in a format of its own.
5. **First start (built, not tried on the Mac yet):** a `macos/` adapter lists folders, opens files, shows the user folders and volumes, starts shells and Terminal, reads owner and group, copies with attributes, and plays videos with an installed ffmpeg (without a sandbox). Deleting moves to the trash; showing the trash and undoing a delete report "not supported", as does the rest. The tabs leave room for the system's window buttons on the left, and Office is left out of the views. Done when filemar starts on the Mac and browses folders: `cargo run -- ~` in the clone.
6. **Keyboard (built, not tried on the Mac yet):** Cmd is a modifier in the shortcut model and in the settings file (`cmd-shift-t`), and `Os` names the keyboard's conventions. On a Mac, Cmd takes the place of Ctrl in every default shortcut, except for switching tabs and the shell. Shortcuts of its own: Cmd+Backspace deletes (with Option for good), Cmd+I properties, Cmd+Shift+W closes the window, Cmd+Shift+Z redoes, Cmd+Shift+H hidden items (Shift+. arrives as another character), Cmd+Option+P preview, Ctrl+Cmd+F full screen, Cmd+R refresh; Cmd+[ and Cmd+] also go back and forward. Enter opens and F2 renames, as elsewhere. Shortcuts are written with the Mac's symbols. Text fields move by words with Option and to the ends with Cmd; in the shell Cmd+C and Cmd+V copy and paste, and Option types characters. Linux and Windows keep theirs.
7. **Menu bar (built, not tried on the Mac yet):** the system's menu bar shows the same menus as the one in the window, which a Mac does not have, plus the program's own menu (About, Settings, updates, Hide, Quit) and Window. Check marks and gray items are asked for when a menu opens; the bar is built again only when its rows change. In a text field, Undo, Copy, Paste and Select all go to the field; in a shell, Copy and Paste go to the shell, and commands on the list's items are gray. To try on the Mac: each menu opens with the right marks, Cmd+C in a field and in a shell, Cmd+Z in an empty field undoes no file operation, Cmd+H, Cmd+M and Cmd+Q.
8. **Finder integration (built, not tried on the Mac yet):** the Finder's tags are read and written (tags with a comma in the name stay on the item, but are not shown), its icons and type names are used, and Quick Look makes the thumbnails. "Open with" lists the applications macOS offers, for folders too, and needs macOS 12. Files go over the clipboard to and from the Finder; a cut list is only a cut inside filemar. Files can be dragged out, and the target decides whether they are copied or moved. While dragging, Option copies, Cmd moves and both make a link. The trash can be listed, restored and emptied, and deleting can be undone: filemar remembers where the items it deleted came from; an item the Finder deleted shows no original place and cannot be put back from filemar. Listing the trash needs Full Disk Access. Volumes on external disks and disk images can be mounted, unmounted and ejected. To try on the Mac: a tag set in each of the two programs, copy and paste in both directions, dragging to the Finder and back with each key, deleting and undoing, ejecting a stick and a disk image.
9. **System (built, not tried on the Mac yet):** the accent color in its light and dark shade and the first of the preferred languages come from the system. The menu bar icon brings the windows back with a click; the right button, or Control and a click, opens its menu. Starting at login is a launch agent (`~/Library/LaunchAgents/filemar.plist`); turned off under Login Items in the system's settings, filemar still shows it as on. "Connect to server" mounts SMB and WebDAV shares below `/Volumes`: without a password macOS takes the keychain's or asks itself, a wrong one comes back to filemar's dialog. Network volumes are disconnected like disks, and network changes are heard at once. `ffmpeg` runs in macOS' `sandbox-exec`: no network, no writing, no other programs or system services, and of the home folder, other volumes and temporary folders only the video itself; where that does not start, it runs without. A folder or the trash that macOS' privacy protection keeps back shows where to allow Full Disk Access. "Open folders with filemar" stays unsupported. To try on the Mac: both clicks on the icon, a login with the setting on, a share with the right, a wrong and no password, a share with a space in its name, disconnecting, hover stills and playback with ffmpeg from Homebrew, `~/.Trash` without Full Disk Access.
10. **Package:** `filemar.app` with `Info.plist` and `.icns`, as a DMG or ZIP; a macOS target in the Makefile. The app gets an ad-hoc signature (`codesign -s -`), which needs no account and which Apple Silicon requires. **The alpha can go out here.**
11. **Updates:** a new package kind that replaces the whole `.app`, since swapping only the program breaks the ad-hoc signature too. The manifest stays signed with filemar's own release key.
12. **Metal in maynard, small parts (built, not tried on the Mac yet):** the pictures of first person and platformer are enlarged with crisp pixels. In first person a click hides the pointer and holds it in place, and moving the mouse looks around without end, with macOS' own pointer speed; Esc, a panel, a menu, another window or closing the window free it where it was. Ctrl and a click is the right button on a Mac, so a weapon's second task is fired with Shift or Option. The shader has not been compiled yet, as that needs Xcode. To try on the Mac: both views on a Retina screen and an ordinary one, looking around with and without a button held, Esc, Cmd+Tab and Cmd+W while the pointer is held.
13. **Metal in maynard, 3D spaces:** shadows, glass, sheets and mouse picking, for Office. The largest single graphics task.
14. **Later, with a developer account (99 USD a year):** Apple signature and notarization.

## What going without Apple's signature means

- After downloading, macOS blocks the first start. Users allow it under System Settings → Privacy & Security → "Open Anyway"; the release notes have to say so.
- macOS may ask again for folder access and Full Disk Access after every update, as an ad-hoc signature changes with each build.

## Risks

- Every phase from 5 on has to be tried on the Mac; the headless sway does not help there.
- Phases 3, 4 and 6 touch Linux and Windows, so both are linted and Linux is started after each.

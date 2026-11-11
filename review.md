# Code review of filemar (2026-11-11)

State reviewed: the working tree on top of commit `fd1206a`. The review is **not complete**: about 40 % of the code
was read (see [Coverage](#coverage)). Five findings were reproduced with a test run; the others are derived from
reading the code and were not executed.

## Reproduced with a test run

1. **Replace empties the file when source and target are the same file.** Copying with "Replace" onto a hard link,
   or through a symlink / junction path, truncates the target first and with it the source. Result in the test: empty
   file, no error reported. `crates/filemar-core/src/file_ops/copy.rs:45`
2. **Copying loses the permissions on Linux.** `run.sh` 755 becomes 644, a private folder 700 becomes 755, a key 600
   becomes 644. Private data is readable by others after a copy, scripts are no longer executable.
   `crates/filemar-core/src/file_ops/copy.rs:56`, `crates/filemar-core/src/file_ops/transfer.rs:272`
3. **A replaced read-only file becomes writable for everyone.** 444 becomes 666, because `set_readonly(false)` sets
   all write bits on Unix. The same happens before deleting, which hits the remaining file of a hard link.
   `crates/filemar-core/src/file_ops/copy.rs:86`
4. **Symbolic links to files are copied as regular files.** Broken symbolic links cannot be copied at all.
   `crates/filemar-core/src/file_ops/transfer.rs:258`
5. **Cancelling or a read error while replacing deletes the target.** The old file is gone and the new one is not
   there. Better: write to a temporary file and rename it over the target.
   `crates/filemar-core/src/file_ops/copy.rs:49`

## Derived from the code (not executed)

### Bugs

- **Folders with an archive ending count as archives.** A real folder `backup.zip` or `x.tar` and everything below
  it is read-only, takes no drops and is not watched, because only the name is checked.
  `crates/filemar/src/archive.rs:22`
- **Thumbnails go stale.** The cache key is folder, name and size, without the modification time. An overwritten
  image shows the old picture until the restart, also after F5. `crates/filemar/src/icons/mod.rs:262`
- **"No thumbnail" is never tried again.** These entries are never evicted either, so the table grows with every
  file shown. `crates/filemar/src/icons/mod.rs:178`
- **Extracting is incomplete on Linux.** Executable bits are lost, symbolic and hard links in tar archives are left
  out silently, and names with `:` are skipped. `crates/filemar-core/src/archive/tar.rs:21`,
  `crates/filemar-core/src/archive/extract.rs:153`
- **Temporary extraction folders are never deleted.** Every open of a file from an archive makes a new copy in
  `filemar-zip-*`; `filemar-nested` is kept as well. `crates/filemar/src/archive.rs:41`
- **A rename in progress is discarded.** When the watcher reloads the whole folder, the typed name is gone.
  `crates/filemar/src/list/nav.rs:216`
- **Folder sizes go stale.** The cache lasts the whole session and is never invalidated.
  `crates/filemar-core/src/folder_sizes.rs:55`
- **"Open with" ignores `Terminal=true`.** Programs like vim start invisibly.
  `crates/filemar-platform/src/linux/desktop_entry.rs:150`
- **Two texts without a translation.** `crates/filemar-core/src/file_ops/transfer.rs:134`,
  `crates/filemar-platform/src/trash.rs:31`

### Security

- **Updates are not signed.** The checksums are in the manifest on the same server as the package. Whoever controls
  the server or an http source delivers any code. `crates/filemar-core/src/update/mod.rs:118`
- **Sockets without access control on Linux.** Single instance and peers use abstract sockets that every local user
  can connect to. A connection that sends nothing also blocks the thread for good, and every further start of
  filemar hangs. `crates/filemar-platform/src/instance.rs:20`

### Performance and memory

- **Undo after moving to the trash is quadratic.** The whole trash is listed again for every file. 5,000 files with
  a full trash take minutes. `crates/filemar-platform/src/trash.rs:33`
- **Deleting makes three stat calls per file.** The scan, the delete loop and `clear_readonly` each ask on their
  own. `crates/filemar-core/src/file_ops/remove.rs:62`
- **Copying only reads and writes 1 MB chunks.** No `copy_file_range`, no reflink, no `CopyFileEx`.
  `crates/filemar-core/src/file_ops/copy.rs:72`
- **Archive folders allocate per entry.** Every folder change calls `to_lowercase` and `format!` for every entry.
  Extracting flat archives is quadratic in `created.contains`. `crates/filemar-core/src/archive/mod.rs:101`,
  `crates/filemar-core/src/archive/extract.rs:75`
- **Memory peaks above the 100 MB budget.** The own image decoder allows 80 megapixels, that is 320 MB per worker.
  The thumbnail cache can hold about 105 MB at 256 px. The content search reads lines of up to 50 MB times 8
  workers. `crates/filemar-platform/src/thumbnail.rs:8`, `crates/filemar/src/icons/mod.rs:27`,
  `crates/filemar-core/src/search/content.rs:157`
- **A cancelled load keeps running.** After navigating away the loader reads the whole folder to the end, statx
  included. `crates/filemar/src/list/loader.rs:72`
- **Finished operations stay.** They are removed only when the user clicks them away in the panel.
  `crates/filemar/src/ops/mod.rs:288`
- **Settings are written without fsync and with a fixed `.tmp` name.** Two filemar processes can disturb each other
  while saving. `crates/filemar-core/src/store.rs:60`

## Without findings

- Clippy over the whole workspace: no warning.
- Terminal emulator: 40,000 rounds of random escape sequences and resizes, no crash.
- Sorting, filtering, applying watcher changes, the plugin supervisor and the Windows folder reader: nothing found
  while reading.

## Coverage

| Area | State |
|---|---|
| `filemar-core` | read, except settings, session, history, custom commands, start arguments, media, dates |
| `filemar-platform` Linux | about two thirds; open: drives, udisks, MIME, icons, network |
| `filemar-platform` Windows | only the folder reader; all the unsafe code (clipboard, drag & drop, tray, context menu, PTY) is open |
| `filemar` (app) | list loading / cache / watcher, operations, icons, archive, start logic read; open: `app/`, tabs, settings, dialogs, widgets, sidebar, terminal UI, preview UI, plugin glue, update |
| `filemar-plugin-host` | supervisor and session read; runtime and protocol open |
| `filemar-plugin-api`, `plugins/*`, scripts | not read |

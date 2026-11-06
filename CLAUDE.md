# filemar – project rules

filemar is a cross-platform (Windows + Linux) file manager in Rust. The UI is **egui** (fixed decision, no other
toolkit). See `PLAN.md` for scope and phases.
FileMan (`..\fileman`, C#/WPF) is a functional reference only – no compatibility with it is required.

## Git

- Commit identity for this repo (set repo-local, never globally): `user.email = dahead@mailbox.org`.
- Remote: `ssh://git@codeberg.org/dahead/FileMar.git` (Codeberg). Linux is tested by pulling from there on a Linux machine.
- Line endings LF (`.gitattributes`), so scripts work on Linux.
- Claude commits locally (unsigned, `commit.gpgsign=false` repo-local); the user pushes. Claude never pushes.

## Hard rules

- **Max 600 lines per code file** (`.rs`, `.ps1`, `.sh`, `.py`, build scripts, …), counting every line including
  comments and blank lines. No exceptions. Split by responsibility into submodules before a file reaches the limit;
  aim for ≤ 400 lines. `tests/loc_limit.rs` enforces this – `cargo test` must pass.
- **US English only** in the project: code, identifiers, types, comments, file and folder names, commit messages,
  log and error texts, UI texts. Other languages only as translation tables (`i18n/<lang>/`).
- The name is **filemar** (crates `filemar-*`, binary `filemar`, config folder `filemar`).
- Platform-specific code only in `crates/filemar-platform/src/{windows,linux}/` behind the `Platform` trait.
- **Performance is the top priority.** Meet the targets in `PLAN.md` §1.4 (e.g. first rows of a 100k-file folder in
  < 10 ms, cached folders < 1 ms, frames < 4 ms). Never do I/O on the UI thread, no per-item heap allocations in hot
  paths, sort/filter on index vectors. Run the benchmarks for every change that touches listing, sorting, filtering,
  rendering or file operations; a regression > 10 % must be fixed before merging.
- UI functions are registered as commands in the command registry; menus, shortcuts and the command palette use it.

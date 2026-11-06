# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

# filemar – project rules

filemar is a cross-platform (Windows + Linux) file manager in Rust. The UI is **egui** (fixed decision, no other
toolkit). See `PLAN.md` for scope and phases.
FileMan (`..\fileman`, C#/WPF) is a functional reference only – no compatibility with it is required.
FileMan is still being developed: before implementing a feature, check its **current** state (`git -C ../fileman log`,
its README and source) instead of relying on the feature lists in `PLAN.md`, which reflect FileMan 0.17.

## Git

- Commit identity for this repo (set repo-local, never globally): `user.email = dahead@mailbox.org`.
- Remote: `ssh://git@codeberg.org/dahead/FileMar.git` (Codeberg). Linux is tested by pulling from there on a Linux machine.
- Line endings LF (`.gitattributes`), so scripts work on Linux.
- Claude commits locally (unsigned, `commit.gpgsign=false` repo-local); the user pushes. Claude never pushes.

## Building

- On Windows build with `cargo` from **PowerShell**, not Git Bash: Git Bash's `/usr/bin/link` shadows the MSVC
  linker (`link.exe`). MSVC comes from VS Professional 2026 ("Desktop development with C++").
- The development machine is a Windows VM used over RDP **without a GPU**: there filemar must run on the CPU
  renderer (wgpu falls back to WARP with ~3.5 fps). Renderers: CPU + GPU with automatic selection, see
  `PLAN.md` §1.1 and `docs/spike.md`. Test UI performance on the VM and on the Linux machine (RTX 4080).
- `spike/` is the phase 0 prototype – reference code to port from, not part of the product.
- Commands (repository root, PowerShell on Windows):
  ```powershell
  cargo build                                      # debug build (console window kept for eprintln! output)
  cargo test                                       # all tests incl. the 600-line limit
  cargo test -p filemar <test_name>                # single test in one crate
  cargo test -p filemar-core --test loc_limit      # line limit only
  cargo clippy --all-targets; cargo fmt --all      # rustfmt.toml: max_width 120
  $env:FILEMAR_RENDERER="gpu"; cargo run --release # renderer: cpu (default) or gpu
  .\scripts\build.ps1 [-Patch|-NoBump]             # tests, minor version bump, release build into publish\
  .\scripts\bench.ps1 [-SaveBaseline]              # criterion benchmarks vs benchmarks\baseline-<host>.json
  ```
  Linux: same cargo commands, `scripts/build.sh [--patch|--no-bump]`, `scripts/bench.sh [--save-baseline]`.
  Version lives in `[workspace.package]`. The dev VM is noisy (other apps load the CPU); the bench script re-measures
  suspected regressions and counts the fastest run.
- Release builds use `windows_subsystem = "windows"` (no console), so `eprintln!` output is invisible there.
- `spike/` is its own standalone workspace – run cargo inside `spike/` (commands in `docs/spike.md` §6).
  The spike uses `FILEMAR_RENDERER=soft|wgpu`, the product `cpu|gpu`.

## Architecture

- `crates/filemar-core`: pure logic, no UI, no platform code. `tests/loc_limit.rs` is registered as an integration
  test of this crate (`[[test]]` in its `Cargo.toml`) because a virtual workspace root cannot own tests.
- Core conventions: no `#[cfg(target_os)]` – platform differences come in as values/traits: `paths::PathCase`
  (case-insensitive paths on Windows), `naming::NameRules`, `dir_reader::DirReader` (fast native enumeration),
  `file_ops::Trash`. Background work takes a `control::Control` (cancel/pause checkpoints). The file list works on
  `listing::Listing` (string arenas, no per-item allocation) and sorts/filters index vectors (`listing::sort`,
  `listing::filter`); `FileItem::name_key` is a precomputed natural-sort prefix key that must agree with
  `natural_cmp` (test `natural_key_agrees_with_natural_cmp`).
- `crates/filemar-platform`: `Platform` trait; `src/windows/` and `src/linux/` are the only places for OS-specific code.
- `crates/filemar`: the binary. No eframe – `runner.rs` is an own winit event loop (egui-winit input, repaint via an
  `EventLoopProxy` user event, drops all window state in `exiting` to avoid the Linux exit crash). `render/` holds the
  `Renderer` trait with `cpu.rs` (egui_software_backend + softbuffer) and `gpu.rs` (egui-wgpu; wgpu is used through
  the `egui_wgpu::wgpu` re-export so versions cannot diverge). `app.rs` is the UI.
- egui needs the `default_fonts` feature explicitly (eframe used to enable it) – without it all text renders as boxes.
- Windows resources (icon, PerMonitorV2/long-path manifest) are embedded by `crates/filemar/build.rs` via `winresource`
  from `assets/windows/`; Linux `.desktop` file and icon are in `assets/linux/`.

## Where we are

Check the **Status** table at the top of `PLAN.md` first; it names the next phase. Work one phase at a time and stop
when it is done – the user starts each phase explicitly.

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

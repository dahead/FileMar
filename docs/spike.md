# Phase 0 – Technology and performance spike: results

Prototype: `spike/` (standalone crate, throw-away). Measured on 2026-11-06.

**Test machine:** Windows 11 VM ("Work VM"), used over RDP, **no GPU** (Red Hat QXL + Microsoft Remote Display
Adapter), 6 threads, Windows Defender real-time protection on. Release build, warm file system cache,
test folder with 100,000 entries (99,000 empty or small files, 1,000 folders) in `%TEMP%`.

## 1. Folder enumeration (`enum_bench`)

| Method | First batch | Complete (100k) | Complete (10k) |
|---|---|---|---|
| `GetFileInformationByHandleEx(FileFullDirectoryInfo)` | **0.48 ms** | **52.7 ms** | **4.5 ms** |
| `FindFirstFileExW(FindExInfoBasic, LARGE_FETCH)` | 0.50 ms | 60.2 ms | 4.6 ms |
| `std::fs::read_dir` + `metadata` | 0.35 ms | 56.1 ms | 5.3 ms |

Findings:
- NTFS returns at most ~64 KB (~535 entries) per call, whatever the buffer size → 64 KB buffer is enough.
- Of the 53 ms, ~46 ms are inside the kernel (one call takes 15–25 ms in large folders, likely NTFS index /
  Defender filter); our own parsing and batching is ~7 ms. The full-listing time is bounded by the OS.
- **Time to first rows is fixed by streaming:** the first batch is handed out after the first kernel call
  (256 entries) – 0.5 ms instead of 20 ms.
- Memory for 100k entries: 9.4–11.8 MB (arena layout, 40-byte entries).

## 2. Sorting and filtering (100k entries, index vectors, rayon)

| Operation | Time |
|---|---|
| Sort by name (natural, case-insensitive) | 10 ms |
| Sort by size / modified | 7–9 ms |
| Sort by type | 12–14 ms |
| Filter (substring, wildcard `*.pdf`, `rep*_3?_*.txt`) | 0.3–0.5 ms |

Sorting runs once after loading; in the real app it moves to a worker thread (it currently causes the
~20 ms p99 frame spikes below).

## 3. Rendering the 100k-row table in egui

Autoscroll benchmark: 50 rows per frame (every frame repaints the full table), window 1200×800.

| Renderer | Adapter | Time between frames (avg) | Frame CPU (avg) | Start → first rows |
|---|---|---|---|---|
| eframe + **wgpu** | Microsoft Basic Render Driver (DX12 WARP, CPU) | **282 ms** (~3.5 fps) | 2.2 ms | 247 ms |
| eframe + **glow** | – | does not start: only OpenGL 1.1 without a GPU, egui needs 2.0+ | – | – |
| **CPU rasterizer + softbuffer** (own runner) | none (GDI) | **7.4 ms** (~135 fps) | 6.1 ms | **148 ms** |

Additional checks with wgpu: present modes (vsync, no vsync, immediate), always-on-top – no change.
An **empty** egui window with wgpu needs 145 ms per frame at 1200×800 and 30 ms at 400×300: the cost scales
with pixels and lies in the WARP/RDP presentation path, not in egui or our code.

The table itself costs ~1 ms per frame to build (only visible rows, formatting reuses buffers).

## 3b. Linux results

**Test machine:** Arch Linux desktop, 16 threads, NVIDIA GeForce RTX 4080, same generated 100k folder in `/tmp`.

| Measurement | Result |
|---|---|
| `getdents64` + parallel `statx`: first batch / complete | 3.4 ms / **33.9 ms** |
| `std::fs::read_dir` + `metadata`: first batch / complete | 0.3 ms / 108.8 ms |
| Sorting (name, size, modified, type) | 10–13 ms |
| Filtering | 0.2–0.5 ms |

| Renderer | Time between frames (avg) | Frame CPU (avg) | Start → first frame | Start → first rows |
|---|---|---|---|---|
| **CPU rasterizer + softbuffer** | 18.3 ms (~55 fps) | 17.5 ms | **3.9 ms** | **12.2 ms** |
| wgpu (RTX 4080, Vulkan) | 7.7 ms (vsync-bound) | 0.9 ms | 274 ms | 291 ms |

Findings:
- `getdents64` + parallel `statx` is 3× faster than `std` and meets the < 50 ms target.
- The first batch (3.4 ms) waits for `statx` of 256 entries; showing names before their stat data would make it
  ~0.3 ms – optional optimization.
- With a fast GPU, wgpu renders frames with much less CPU, but needs ~270 ms to start; the CPU renderer starts
  in 4 ms and still reaches ~55 fps while repainting the whole table every frame. The CPU renderer is slower per
  frame here than on the Windows VM (7.4 ms), most likely because of more pixels (display scale) – it is
  single-threaded; tile-parallel rasterizing with rayon is a possible later optimization (done after phase 16:
  `crates/filemar-egui-software`, about half the frame time).
- Bug found: `list_ui` with the CPU renderer crashed (segfault) when closing on Linux – window and softbuffer
  surface were dropped after the X11/Wayland connection was closed. Fixed by releasing them in `exiting()`.

## 4. Decisions

1. **UI stays egui, but filemar uses its own runner instead of eframe** (refined afterwards: CPU and GPU
   renderer with automatic selection, see `PLAN.md` §1.1): `winit` + `egui-winit` +
   CPU rasterizer (`egui_software_backend`, here via its egui 0.37 port `hdrshot-egui-backend`) +
   `softbuffer` (GDI on Windows, X11/Wayland shared memory on Linux). This is the default renderer –
   it is fast on machines without a GPU (VMs, RDP) and needs no DirectX/OpenGL at all.
   A GPU renderer (wgpu) can be added later as an option for machines where it is faster (high-DPI, 4K);
   Linux confirmed the trade-off: wgpu frames are cheaper on a strong GPU, but the CPU path starts ~70× faster
   (4 ms vs. 274 ms) and is fluid enough.
   Consequence: multi-window (egui viewports) must be implemented in our runner – planned for phase 6.
2. **Windows enumeration:** `GetFileInformationByHandleEx(FileFullDirectoryInfo)`, 64 KB buffer,
   first batch after the first kernel call. **Linux:** `getdents64` + parallel `statx` (33.9 ms for 100k).
3. Data layout (string arenas + fixed-size entries), index-vector sorting with rayon, memchr filter:
   confirmed, targets met.
4. Adjusted performance targets: "complete listing of 100k" < 60 ms on Windows (OS-bound); first rows < 1 ms
   after the folder is opened (enumeration) – the 148 ms at startup are window creation.

## 5. Not yet checked in phase 0 (moved)

| Item | Moved to |
|---|---|
| Embedded terminal (`egui_term`) with the own runner | phase 10 (check `egui_term` egui version first) |
| Drag files out to Explorer/Nautilus, native Windows context menu | phase 8 |
| Custom title bar with tabs, window dragging/snap | phase 4 |
| Multiple windows in the own runner | phase 6 |

## 6. Running the spike

Windows (PowerShell – not Git Bash, its `link` shadows the MSVC linker):

```powershell
cd spike
cargo build --release --bins
.\target\release\enum_bench.exe --files 100000 --runs 9          # creates %TEMP%\filemar-bench-100000 once
$env:FILEMAR_RENDERER="soft"; $env:FILEMAR_SPIKE_AUTOSCROLL="1"; .\target\release\list_ui.exe
```

Linux:

```sh
cd spike
cargo build --release --bins
./target/release/enum_bench --files 100000 --runs 9               # creates /tmp/filemar-bench-100000 once
FILEMAR_RENDERER=soft FILEMAR_SPIKE_AUTOSCROLL=1 ./target/release/list_ui
FILEMAR_RENDERER=wgpu FILEMAR_SPIKE_AUTOSCROLL=1 ./target/release/list_ui
```

`list_ui` without `FILEMAR_SPIKE_AUTOSCROLL` stays open for manual testing (sort by clicking the headers,
filter box, Ctrl/Shift selection, arrow keys). Other variables: `FILEMAR_FRAMES` (default 300),
`FILEMAR_EMPTY=1` (no table), `FILEMAR_SIZE=1600x1000`, `FILEMAR_PRESENT`, `FILEMAR_TOPMOST=1`.

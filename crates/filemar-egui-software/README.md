# filemar-egui-software

filemar's CPU rasterizer for egui (`render/cpu.rs` draws with it on machines without a usable GPU).

It is the rasterizer of [egui_software_backend](https://github.com/DGriffin91/egui_software_backend) 0.0.3 by
DGriffin91, licensed MIT OR Apache-2.0 (see the license files in this folder), in the egui 0.37 port published as
`hdrshot-egui-backend` 0.2.0 (texture deltas applied per batch, `ahash` as a direct dependency, no winit runner).
Changes in filemar:

- Split into modules of at most 600 lines (filemar's rule): `lib.rs` (API, blit), `prims.rs` (rasterizing
  primitives), `canvas.rs` (tile canvas, textures, buffer views), `math/vec4_ops.rs`.
- Parallel on an own rayon pool (at most 8 threads, `pool()`): hashing the primitives and rasterizing the new ones,
  updating the canvas tiles and the blit to the frame buffer in bands of tile rows. Everything the pool works with
  is allocated and freed on the calling thread (memory a pool thread allocates stays with its allocator heap while
  it is idle). Same pixels as before (theme screenshots compared byte for byte).
- The hash of a primitive comes straight from egui's mesh; the pixel copy of the mesh is only made for primitives
  that are not cached yet (before: for every primitive of every frame).

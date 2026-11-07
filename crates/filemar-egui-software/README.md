# filemar-egui-software

filemar's CPU rasterizer for egui (`render/cpu.rs` draws with it on machines without a usable GPU).

It is the rasterizer of [egui_software_backend](https://github.com/DGriffin91/egui_software_backend) 0.0.3 by
DGriffin91, licensed MIT OR Apache-2.0 (see the license files in this folder), in the egui 0.37 port published as
`hdrshot-egui-backend` 0.2.0 (texture deltas applied per batch, `ahash` as a direct dependency, no winit runner).
Changes in filemar:

- Split into modules of at most 600 lines (filemar's rule): `lib.rs` (API, blit), `prims.rs` (rasterizing
  primitives), `canvas.rs` (tile canvas, textures, buffer views), `math/vec4_ops.rs`.

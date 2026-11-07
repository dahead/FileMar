//! Rasterizing egui primitives: directly into the frame buffer, or each into its own cached buffer.

use super::*;

/// Primitives one rayon task takes at least (most are small: a label, an icon).
const PRIMS_PER_TASK: usize = 16;

impl EguiSoftwareRender {
    /// Render directly into buffer without cache. This is much slower and mainly intended for testing.
    pub(crate) fn render_direct(
        &mut self,
        direct_draw_buffer: &mut BufferMutRef,
        paint_jobs: &[egui::ClippedPrimitive],
        textures_delta: &egui::TexturesDelta,
        pixels_per_point: f32,
    ) {
        self.set_textures(textures_delta);

        self.target_size = vec2(direct_draw_buffer.width as f32, direct_draw_buffer.height as f32);

        for egui::ClippedPrimitive { clip_rect, primitive } in paint_jobs.iter() {
            let input_mesh = match primitive {
                egui::epaint::Primitive::Mesh(input_mesh) => input_mesh,
                egui::epaint::Primitive::Callback(_) => {
                    continue;
                }
            };

            if input_mesh.vertices.is_empty() || input_mesh.indices.is_empty() {
                continue;
            }

            let clip_rect = egui::Rect { min: clip_rect.min * pixels_per_point, max: clip_rect.max * pixels_per_point };

            let mut mesh_min = egui::Vec2::splat(f32::MAX);
            let mut mesh_max = egui::Vec2::splat(-f32::MAX);

            let px_mesh = self.prepare_px_mesh(pixels_per_point, input_mesh, &mut mesh_min, &mut mesh_max);

            let mesh_size = mesh_max - mesh_min;
            if mesh_size.x > 8192.0 || mesh_size.y > 8192.0 {
                // TODO it occasionally tries to make giant buffers in the first couple frames initially for some reason.
                continue;
            }

            let render_in_low_precision = mesh_size.x > 4096.0 || mesh_size.y > 4096.0;
            if render_in_low_precision {
                draw_egui_mesh::<2>(
                    self.simd_impl,
                    &self.textures,
                    direct_draw_buffer,
                    &clip_rect,
                    &px_mesh,
                    Vec2::ZERO,
                    self.allow_raster_opt,
                    self.convert_tris_to_rects,
                );
            } else {
                draw_egui_mesh::<8>(
                    self.simd_impl,
                    &self.textures,
                    direct_draw_buffer,
                    &clip_rect,
                    &px_mesh,
                    Vec2::ZERO,
                    self.allow_raster_opt,
                    self.convert_tris_to_rects,
                );
            }
        }

        self.free_textures(textures_delta);
    }

    pub(crate) fn prepare_px_mesh(
        &self,
        pixels_per_point: f32,
        mesh: &egui::Mesh,
        mesh_min: &mut Vec2,
        mesh_max: &mut Vec2,
    ) -> Mesh {
        let mut px_mesh = mesh.clone();

        for v in px_mesh.vertices.iter_mut() {
            v.pos *= pixels_per_point;

            match self.output_field_order {
                ColorFieldOrder::Rgba => (), // egui uses rgba
                ColorFieldOrder::Bgra => {
                    let d = swizzle_rgba_bgra(v.color.to_array());
                    v.color = Color32::from_rgba_premultiplied(d[0], d[1], d[2], d[3]);
                }
            }

            *mesh_min = mesh_min.min(v.pos.to_vec2());
            *mesh_max = mesh_max.max(v.pos.to_vec2());
        }

        // Make all the tris face forward (ccw) to simplify rasterization.
        // TODO perf: could store the area so it's not recomputed later.
        for i in (0..px_mesh.indices.len()).step_by(3) {
            let i0 = px_mesh.indices[i] as usize;
            let i1 = px_mesh.indices[i + 1] as usize;
            let i2 = px_mesh.indices[i + 2] as usize;
            let v0 = px_mesh.vertices[i0];
            let v1 = px_mesh.vertices[i1];
            let v2 = px_mesh.vertices[i2];
            let area = egui_orient2df(&v0.pos, &v1.pos, &v2.pos);
            if area < 0.0 {
                px_mesh.indices.swap(i + 1, i + 2);
            }
        }
        px_mesh
    }

    pub(crate) fn render_prims_to_cache(&mut self, paint_jobs: &[egui::ClippedPrimitive], pixels_per_point: f32) {
        struct CacheReuse {
            seen_this_frame: bool,
            z_order: usize,
            min_x: usize,
            min_y: usize,
            rendered_this_frame: bool,
            hash: u32,
        }

        /// A primitive to rasterize into a new cache entry.
        struct NewPrim {
            hash: u32,
            prim_idx: usize,
            min: [usize; 2],
            size: [usize; 2],
            clip_rect: egui::Rect,
            offset: Vec2,
        }

        enum CacheUpdate {
            CacheReuse(CacheReuse),
            New(NewPrim),
            None,
        }

        // Render paint jobs in parallel (hashing every mesh is a large part of a frame even when nothing changed).
        let iter = paint_jobs.par_iter().enumerate().with_min_len(PRIMS_PER_TASK);

        let updates: Vec<CacheUpdate> = iter
            .map(|(prim_idx, egui::ClippedPrimitive { clip_rect, primitive })| {
                let input_mesh = match primitive {
                    egui::epaint::Primitive::Mesh(input_mesh) => input_mesh,
                    egui::epaint::Primitive::Callback(_) => {
                        return CacheUpdate::None;
                    }
                };

                if input_mesh.vertices.is_empty() || input_mesh.indices.is_empty() {
                    return CacheUpdate::None;
                }

                let clip_rect =
                    egui::Rect { min: clip_rect.min * pixels_per_point, max: clip_rect.max * pixels_per_point };

                // Bounds and hash straight from egui's mesh: the pixel copy (`prepare_px_mesh`) is only made for
                // primitives that are not cached yet, not for every primitive of every frame.
                let mut mesh_min = egui::Vec2::splat(f32::MAX);
                let mut mesh_max = egui::Vec2::splat(-f32::MAX);
                for v in &input_mesh.vertices {
                    let pos = (v.pos * pixels_per_point).to_vec2();
                    mesh_min = mesh_min.min(pos);
                    mesh_max = mesh_max.max(pos);
                }

                let cropped_min = mesh_min.max(clip_rect.min.to_vec2());
                let cropped_max = mesh_max.min(clip_rect.max.to_vec2());
                let clip_rect =
                    egui::Rect { min: Pos2::ZERO, max: (cropped_max - cropped_min).to_pos2() + egui::Vec2::splat(0.5) };

                let hash = {
                    let mut hasher = Hash32::new_fnv();

                    hasher.hash_wrap(clip_rect.min.x.to_bits());
                    hasher.hash_wrap(clip_rect.min.y.to_bits());
                    hasher.hash_wrap(clip_rect.max.x.to_bits());
                    hasher.hash_wrap(clip_rect.max.y.to_bits());
                    hasher.hash_wrap(match input_mesh.texture_id {
                        egui::TextureId::Managed(id) => id as u32,
                        egui::TextureId::User(id) => id as u32 + 9358476,
                    });
                    for ind in &input_mesh.indices {
                        let mut v = input_mesh.vertices[*ind as usize];
                        v.pos = v.pos * pixels_per_point;

                        // Tried to do this to avoid full redraws when moving a window but it was resulting in some
                        // meshes to be matches incorrectly in the ui gradient portion of the egui color test:
                        //let pos = v.pos - cropped_min;

                        // It's much faster to not wrap for every field. General ordering should be sufficiently preserved.
                        hasher.hash(v.pos.x.to_bits());
                        hasher.hash(v.pos.y.to_bits());
                        hasher.hash(v.uv.x.to_bits());
                        hasher.hash(v.uv.y.to_bits());
                        hasher.hash(u32::from_le_bytes(v.color.to_array()));
                        hasher.fnv_wrap();
                    }
                    hasher.hash_wrap(input_mesh.indices.len() as u32);
                    hasher.finalize()
                };

                if self.cached_primitives.contains_key(&hash) {
                    CacheUpdate::CacheReuse(CacheReuse {
                        hash,
                        seen_this_frame: true,
                        z_order: prim_idx,
                        min_x: cropped_min.x as usize,
                        min_y: cropped_min.y as usize,
                        rendered_this_frame: false,
                    })
                } else {
                    let min_x = cropped_min.x as usize;
                    let min_y = cropped_min.y as usize;
                    let width = (cropped_max.x.ceil() as usize) - min_x;
                    let height = (cropped_max.y.ceil() as usize) - min_y;

                    if width > 8192 || height > 8192 {
                        // TODO it occasionally tries to make giant buffers in the first couple frames initially for some reason.
                        return CacheUpdate::None;
                    }

                    if width == 0 || height == 0 {
                        return CacheUpdate::None;
                    }

                    let offset = -vec2(cropped_min.x.floor(), cropped_min.y.floor());
                    CacheUpdate::New(NewPrim {
                        hash,
                        prim_idx,
                        min: [min_x, min_y],
                        size: [width, height],
                        clip_rect,
                        offset,
                    })
                }
            })
            .collect::<Vec<_>>();

        // Everything the pool works with is allocated here, on the calling thread, and freed here as well: the pool
        // threads only fill buffers. Memory a pool thread allocates stays with its allocator heap while the thread
        // is idle (between frames, i.e. most of the time) – several MB per thread.
        let mut new_prims = Vec::new();
        for update in updates {
            match update {
                CacheUpdate::CacheReuse(cache_reuse) => {
                    if let Some(cached_primitive) = self.cached_primitives.get_mut(&cache_reuse.hash) {
                        cached_primitive.seen_this_frame = cache_reuse.seen_this_frame;
                        cached_primitive.z_order = cache_reuse.z_order;
                        cached_primitive.min_x = cache_reuse.min_x;
                        cached_primitive.min_y = cache_reuse.min_y;
                        cached_primitive.rendered_this_frame = cache_reuse.rendered_this_frame;
                    }
                }
                CacheUpdate::New(new) => {
                    let [x, y] = new.min;
                    let [w, h] = new.size;
                    let prim = CachedPrimitive::new(x, y, w, h, new.prim_idx);
                    let egui::epaint::Primitive::Mesh(mesh) = &paint_jobs[new.prim_idx].primitive else { continue };
                    let (mut min, mut max) = (Vec2::ZERO, Vec2::ZERO);
                    let px_mesh = self.prepare_px_mesh(pixels_per_point, mesh, &mut min, &mut max);
                    new_prims.push((new, prim, px_mesh));
                }
                CacheUpdate::None => (),
            }
        }
        let this = &*self;
        new_prims.par_iter_mut().for_each(|(new, prim, px_mesh)| {
            let [width, height] = new.size;
            let mut buffer_ref = BufferMutRef {
                data: &mut prim.buffer,
                width,
                height,
                width_extent: width - 1,
                height_extent: height - 1,
            };
            if width > 4096 || height > 4096 {
                // Seems to not be an issue in direct draw? Seems like a bug.
                draw_egui_mesh::<2>(
                    this.simd_impl,
                    &this.textures,
                    &mut buffer_ref,
                    &new.clip_rect,
                    px_mesh,
                    new.offset,
                    this.allow_raster_opt,
                    this.convert_tris_to_rects,
                );
            } else {
                draw_egui_mesh::<8>(
                    this.simd_impl,
                    &this.textures,
                    &mut buffer_ref,
                    &new.clip_rect,
                    px_mesh,
                    new.offset,
                    this.allow_raster_opt,
                    this.convert_tris_to_rects,
                );
            }
            prim.update_occupied_tiles(this.tiles_dim[0], this.tiles_dim[1]);
        });
        self.prims_updated_this_frame += new_prims.len();
        for (new, prim, _) in new_prims {
            self.cached_primitives.insert(new.hash, prim);
        }
    }
}

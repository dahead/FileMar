//! Rasterizing egui primitives: directly into the frame buffer, or each into its own cached buffer.

use super::*;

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

        enum CacheUpdate {
            CacheReuse(CacheReuse),
            New(u32, CachedPrimitive),
            None,
        }

        // Render paint jobs in parallel

        let iter = paint_jobs.iter().enumerate();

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

                let mut mesh_min = egui::Vec2::splat(f32::MAX);
                let mut mesh_max = egui::Vec2::splat(-f32::MAX);

                let px_mesh = self.prepare_px_mesh(pixels_per_point, input_mesh, &mut mesh_min, &mut mesh_max);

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
                    hasher.hash_wrap(match px_mesh.texture_id {
                        egui::TextureId::Managed(id) => id as u32,
                        egui::TextureId::User(id) => id as u32 + 9358476,
                    });
                    for ind in &px_mesh.indices {
                        let v = px_mesh.vertices[*ind as usize];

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
                    hasher.hash_wrap(px_mesh.indices.len() as u32);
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

                    let render_in_low_precision = width > 4096 || height > 4096;

                    let mut prim = CachedPrimitive::new(min_x, min_y, width, height, prim_idx);
                    let mut buffer_ref = BufferMutRef {
                        data: &mut prim.buffer,
                        width,
                        height,
                        width_extent: width - 1,
                        height_extent: height - 1,
                    };

                    let offset = -vec2(cropped_min.x.floor(), cropped_min.y.floor());

                    if render_in_low_precision {
                        // Seems to not be an issue in direct draw? Seems like a bug.
                        draw_egui_mesh::<2>(
                            self.simd_impl,
                            &self.textures,
                            &mut buffer_ref,
                            &clip_rect,
                            &px_mesh,
                            offset,
                            self.allow_raster_opt,
                            self.convert_tris_to_rects,
                        );
                    } else {
                        draw_egui_mesh::<8>(
                            self.simd_impl,
                            &self.textures,
                            &mut buffer_ref,
                            &clip_rect,
                            &px_mesh,
                            offset,
                            self.allow_raster_opt,
                            self.convert_tris_to_rects,
                        );
                    }
                    prim.update_occupied_tiles(self.tiles_dim[0], self.tiles_dim[1]);
                    CacheUpdate::New(hash, prim)
                }
            })
            .collect::<Vec<_>>();

        updates.into_iter().for_each(|update| match update {
            CacheUpdate::CacheReuse(cache_reuse) => {
                if let Some(cached_primitive) = self.cached_primitives.get_mut(&cache_reuse.hash) {
                    cached_primitive.seen_this_frame = cache_reuse.seen_this_frame;
                    cached_primitive.z_order = cache_reuse.z_order;
                    cached_primitive.min_x = cache_reuse.min_x;
                    cached_primitive.min_y = cache_reuse.min_y;
                    cached_primitive.rendered_this_frame = cache_reuse.rendered_this_frame;
                }
            }
            CacheUpdate::New(hash, prim) => {
                self.prims_updated_this_frame += 1;
                self.cached_primitives.insert(hash, prim);
            }
            CacheUpdate::None => (),
        });
    }
}

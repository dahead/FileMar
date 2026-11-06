//! Copy of all live egui textures, kept only while a renderer switch may still happen.
//!
//! egui sends every texture (e.g. the font atlas) once and afterwards only patches. A renderer created later has
//! none of them, so the switch hands it the mirrored textures as one full upload. Whole images are shared with
//! egui's deltas (`Arc`, no copy); only patches are copied into the mirrored image.

use egui::ColorImage;
use egui::epaint::{ImageData, ImageDelta, TextureId};
use egui::{TextureOptions, TexturesDelta};
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Default)]
pub struct TextureMirror {
    textures: HashMap<TextureId, (Arc<ColorImage>, TextureOptions)>,
}

impl TextureMirror {
    /// Records what `delta` does to the textures (call with every delta handed to the active renderer).
    pub fn apply(&mut self, delta: &TexturesDelta) {
        for (id, deltas) in &delta.set {
            for d in deltas {
                let ImageData::Color(image) = &d.image;
                match d.pos {
                    None => {
                        self.textures.insert(*id, (image.clone(), d.options));
                    }
                    Some(pos) => {
                        if let Some((target, options)) = self.textures.get_mut(id) {
                            patch(Arc::make_mut(target), image.as_ref(), pos);
                            *options = d.options;
                        }
                    }
                }
            }
        }
        for id in &delta.free {
            self.textures.remove(id);
        }
    }

    /// A delta that uploads every mirrored texture as a whole.
    pub fn full_upload(&self) -> TexturesDelta {
        let mut delta = TexturesDelta::default();
        for (id, (image, options)) in &self.textures {
            delta.set.insert(*id, [ImageDelta::full(ImageData::Color(image.clone()), *options)].into_iter().collect());
        }
        delta
    }
}

/// Copies `patch` into `target` at `pos`, row by row (clipped to the target).
fn patch(target: &mut ColorImage, patch: &ColorImage, pos: [usize; 2]) {
    let [tw, th] = target.size;
    let [pw, ph] = patch.size;
    let w = pw.min(tw.saturating_sub(pos[0]));
    for y in 0..ph.min(th.saturating_sub(pos[1])) {
        let dst = (pos[1] + y) * tw + pos[0];
        target.pixels[dst..dst + w].copy_from_slice(&patch.pixels[y * pw..y * pw + w]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Color32;

    fn image(w: usize, h: usize, c: u8) -> ColorImage {
        ColorImage::new([w, h], vec![Color32::from_gray(c); w * h])
    }

    fn delta(id: u64, d: ImageDelta) -> TexturesDelta {
        let mut delta = TexturesDelta::default();
        delta.set.insert(TextureId::Managed(id), [d].into_iter().collect());
        delta
    }

    #[test]
    fn patches_are_applied_to_the_mirrored_image() {
        let mut mirror = TextureMirror::default();
        let mut first = delta(0, ImageDelta::full(image(4, 4, 0), TextureOptions::LINEAR));
        mirror.apply(&first);
        first.clear();
        let mut second = delta(0, ImageDelta::partial([1, 2], image(2, 1, 9), TextureOptions::LINEAR));
        mirror.apply(&second);
        second.clear();

        let mut upload = mirror.full_upload();
        let ImageData::Color(img) = &upload.set[&TextureId::Managed(0)][0].image;
        let gray: Vec<u8> = img.pixels.iter().map(|p| p.r()).collect();
        assert_eq!(gray, [0, 0, 0, 0, 0, 0, 0, 0, 0, 9, 9, 0, 0, 0, 0, 0]);
        upload.clear();
    }

    #[test]
    fn freed_textures_are_not_uploaded() {
        let mut mirror = TextureMirror::default();
        let mut set = delta(1, ImageDelta::full(image(1, 1, 5), TextureOptions::LINEAR));
        mirror.apply(&set);
        set.clear();
        let mut free = TexturesDelta::default();
        free.free.insert(TextureId::Managed(1));
        mirror.apply(&free);
        free.clear();
        assert!(mirror.full_upload().is_empty());
    }
}

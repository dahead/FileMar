//! The disc icon of optical drives, drawn at load: a silver disc with a blue sheen, a lighter hub and a hole,
//! smoothed at the edges.

/// A disc of `size` × `size` pixels in straight RGBA.
pub fn disc(size: u32) -> Vec<u8> {
    let c = size as f32 / 2.0;
    let outer = c - 1.0;
    let hub = outer * 0.34;
    let hole = outer * 0.13;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let (dx, dy) = (x as f32 + 0.5 - c, y as f32 + 0.5 - c);
            let d = (dx * dx + dy * dy).sqrt();
            // Coverage of the ring between the hole and the rim, one pixel of smoothing on both edges.
            let alpha = (outer - d + 0.5).clamp(0.0, 1.0) * (d - hole + 0.5).clamp(0.0, 1.0);
            let color = if d < hub {
                [0xE4, 0xE7, 0xEC]
            } else if outer - d < 1.2 || d - hub < 1.0 {
                [0x8A, 0x92, 0xA0]
            } else {
                // Two bright blue bands that turn with the angle, like light on a disc.
                let sheen = 0.5 + 0.5 * (2.0 * dy.atan2(dx) + 0.6).cos();
                mix([0xC9, 0xCE, 0xD6], [0x3D, 0x6F, 0xD1], sheen * 0.6)
            };
            rgba.extend_from_slice(&[color[0], color[1], color[2], (alpha * 255.0).round() as u8]);
        }
    }
    rgba
}

fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    [m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2])]
}

#[cfg(test)]
mod tests {
    #[test]
    fn corners_and_hole_are_transparent_the_ring_is_not() {
        let size = 64;
        let px = super::disc(size);
        let alpha = |x: u32, y: u32| px[((y * size + x) * 4 + 3) as usize];
        assert_eq!(px.len(), (size * size * 4) as usize);
        assert_eq!((alpha(0, 0), alpha(32, 32)), (0, 0));
        assert_eq!(alpha(32, 10), 255);
    }
}

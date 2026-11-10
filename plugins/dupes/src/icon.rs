//! The icon of the Duplicates folder (its tab and address bar): two pages, one behind the other, in the neutral gray
//! of filemar's other plugin icons.

/// Straight RGBA, `size × size`.
pub fn pixels(size: u32) -> Vec<u8> {
    let s = size as f32;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    // A page's outline: (left, top) of its square of 0.56 × 0.68, line width 0.09.
    let outline = |px: f32, py: f32, left: f32, top: f32| {
        let (right, bottom) = (left + 0.56, top + 0.68);
        let inside = (left..=right).contains(&px) && (top..=bottom).contains(&py);
        let inner = (left + 0.09..=right - 0.09).contains(&px) && (top + 0.09..=bottom - 0.09).contains(&py);
        inside && !inner
    };
    let filled =
        |px: f32, py: f32, left: f32, top: f32| (left..=left + 0.56).contains(&px) && (top..=top + 0.68).contains(&py);
    for y in 0..size {
        for x in 0..size {
            let (px, py) = ((x as f32 + 0.5) / s, (y as f32 + 0.5) / s);
            // The front page covers the back one.
            let front = filled(px, py, 0.36, 0.26);
            let on = outline(px, py, 0.36, 0.26) || (!front && outline(px, py, 0.08, 0.06));
            rgba.extend_from_slice(&[0x8B, 0x8D, 0x98, if on { 255 } else { 0 }]);
        }
    }
    rgba
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_icon_has_one_pixel_each_and_a_clear_corner() {
        let pixels = super::pixels(32);
        assert_eq!(pixels.len(), 32 * 32 * 4);
        assert_eq!(pixels[3], 0);
        assert!(pixels.chunks(4).any(|p| p[3] == 255));
    }
}

//! The squarified treemap layout (Bruls, Huizing, van Wijk).

/// A rectangle (x, y, width, height).
pub type Rect = [f32; 4];

/// Squarified treemap (Bruls, Huizing, van Wijk): places `sizes` (largest first) into `area`, as close to squares
/// as possible. Returns one rectangle per size, in the same order; zero sizes get empty rectangles.
pub fn squarify(sizes: &[u64], area: Rect, out: &mut Vec<Rect>) {
    out.clear();
    out.resize(sizes.len(), [area[0], area[1], 0.0, 0.0]);
    let total: f64 = sizes.iter().map(|&s| s as f64).sum();
    if total <= 0.0 || area[2] <= 0.0 || area[3] <= 0.0 {
        return;
    }
    let scale = (area[2] as f64 * area[3] as f64) / total;
    let [mut x, mut y, mut w, mut h] = area.map(f64::from);
    let mut start = 0;
    while start < sizes.len() {
        let side = w.min(h);
        // Grow the row while the worst aspect ratio improves.
        let mut end = start + 1;
        let mut row_sum = sizes[start] as f64 * scale;
        let mut best = worst(sizes[start] as f64 * scale, sizes[start] as f64 * scale, row_sum, side);
        while end < sizes.len() {
            let a = sizes[end] as f64 * scale;
            let max = sizes[start] as f64 * scale;
            let ratio = worst(max, a, row_sum + a, side);
            if ratio > best {
                break;
            }
            best = ratio;
            row_sum += a;
            end += 1;
        }
        let thickness = if side > 0.0 { row_sum / side } else { 0.0 };
        let mut offset = 0.0;
        for (i, &s) in sizes.iter().enumerate().take(end).skip(start) {
            let length = if thickness > 0.0 { s as f64 * scale / thickness } else { 0.0 };
            out[i] = if w >= h {
                [x as f32, (y + offset) as f32, thickness as f32, length as f32]
            } else {
                [(x + offset) as f32, y as f32, length as f32, thickness as f32]
            };
            offset += length;
        }
        if w >= h {
            x += thickness;
            w -= thickness;
        } else {
            y += thickness;
            h -= thickness;
        }
        start = end;
    }
}

/// Worst aspect ratio of a row with largest area `max`, smallest `min` and total `sum` along `side`.
fn worst(max: f64, min: f64, sum: f64, side: f64) -> f64 {
    let s2 = side * side;
    let sum2 = sum * sum;
    (s2 * max / sum2).max(sum2 / (s2 * min.max(f64::MIN_POSITIVE)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn squarify_fills_the_area() {
        let sizes = [6, 6, 4, 3, 2, 2, 1];
        let mut rects = Vec::new();
        squarify(&sizes, [0.0, 0.0, 6.0, 4.0], &mut rects);
        let area: f32 = rects.iter().map(|r| r[2] * r[3]).sum();
        assert!((area - 24.0).abs() < 0.01);
        for (r, &s) in rects.iter().zip(&sizes) {
            assert!((r[2] * r[3] - s as f32).abs() < 0.01, "area follows the size");
            assert!(r[0] >= -0.01 && r[1] >= -0.01 && r[0] + r[2] <= 6.01 && r[1] + r[3] <= 4.01, "inside");
        }
        // The first two (6 and 6) form the first column of the wide area: near squares.
        assert!((rects[0][2] - 3.0).abs() < 0.01 && (rects[0][3] - 2.0).abs() < 0.01);
    }

    #[test]
    fn squarify_handles_nothing_to_place() {
        let mut rects = Vec::new();
        squarify(&[0, 0], [0.0, 0.0, 10.0, 10.0], &mut rects);
        assert_eq!(rects.len(), 2);
        assert_eq!(rects[0][2] * rects[0][3], 0.0);
    }
}

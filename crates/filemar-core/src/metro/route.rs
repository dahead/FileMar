//! The ways of the metro map: a line's corners with each bend rounded. Bends are octilinear (90° and 45°), so a
//! quadratic curve through the corner is close enough to an arc and needs no trigonometry per point.

/// Points of one rounded bend.
const BEND_STEPS: usize = 5;

fn sub(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn len(v: [f32; 2]) -> f32 {
    (v[0] * v[0] + v[1] * v[1]).sqrt()
}

/// Appends the line through `corners` to `out`, each bend rounded with `radius` (less where a leg is too short for
/// it: two bends share a leg half and half). Corners on top of each other and straight joints are skipped.
pub fn round(corners: &[[f32; 2]], radius: f32, out: &mut Vec<[f32; 2]>) {
    let mut pts = [[0.0f32; 2]; 8];
    let mut n = 0;
    for &c in corners.iter().take(pts.len()) {
        if n > 0 && len(sub(c, pts[n - 1])) < 0.01 {
            continue;
        }
        pts[n] = c;
        n += 1;
    }
    if n == 0 {
        return;
    }
    out.push(pts[0]);
    for i in 1..n.saturating_sub(1) {
        let (a, p, c) = (pts[i - 1], pts[i], pts[i + 1]);
        let (v1, v2) = (sub(p, a), sub(c, p));
        let (l1, l2) = (len(v1), len(v2));
        let (u1, u2) = ([v1[0] / l1, v1[1] / l1], [v2[0] / l2, v2[1] / l2]);
        let cos = (u1[0] * u2[0] + u1[1] * u2[1]).clamp(-1.0, 1.0);
        if cos > 0.9999 {
            continue;
        }
        // Tangent length of a circle of `radius` in a turn of angle θ: r·tan(θ/2) = r·sqrt((1-cos)/(1+cos)).
        let tan_half = ((1.0 - cos) / (1.0 + cos).max(1e-4)).sqrt();
        let t = (radius * tan_half).min(l1 / 2.0).min(l2 / 2.0);
        let s = [p[0] - u1[0] * t, p[1] - u1[1] * t];
        let e = [p[0] + u2[0] * t, p[1] + u2[1] * t];
        for k in 0..=BEND_STEPS {
            let f = k as f32 / BEND_STEPS as f32;
            let (w0, w1, w2) = ((1.0 - f) * (1.0 - f), 2.0 * (1.0 - f) * f, f * f);
            out.push([w0 * s[0] + w1 * p[0] + w2 * e[0], w0 * s[1] + w1 * p[1] + w2 * e[1]]);
        }
    }
    if n > 1 {
        out.push(pts[n - 1]);
    }
}

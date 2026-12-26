// maynard: draws a veil (gpui's scene::veil): the picture beneath it is smeared to the sides, then up and down, and
// tinted, except for the areas it leaves clear. The HLSL and Metal shaders of the same names do the same.

// `VeilValues` in gpui. Rectangles are the left, top, right and bottom edge in pixels.
struct Veil {
    covered: vec4<f32>,
    tint: vec4<f32>,
    window_size: vec2<f32>,
    blur: f32,
    opacity: f32,
}

@group(0) @binding(0) var<uniform> veil: Veil;
// What was drawn beneath the veil.
@group(0) @binding(1) var beneath: texture_2d<f32>;
// The same smeared to the sides.
@group(0) @binding(2) var smeared: texture_2d<f32>;

// The pixel of `picture` at `pixel`; beyond the veil's edge the one at the edge.
fn veil_pixel(picture: texture_2d<f32>, pixel: vec2<i32>) -> vec4<f32> {
    let first = vec2<i32>(veil.covered.xy);
    let last = max(vec2<i32>(veil.covered.zw) - 1, first);
    return textureLoad(picture, clamp(pixel, first, last), 0);
}

// The average around `pixel` along `direction`, weighted by a bell curve.
fn veil_smear(picture: texture_2d<f32>, pixel: vec2<i32>, direction: vec2<i32>) -> vec4<f32> {
    let reach = i32(ceil(veil.blur * 3.0));
    var sum = veil_pixel(picture, pixel);
    var weights = 1.0;
    for (var step = 1; step <= reach; step++) {
        let distance = f32(step) / veil.blur;
        let weight = exp(-0.5 * distance * distance);
        sum += weight * (veil_pixel(picture, pixel - direction * step) + veil_pixel(picture, pixel + direction * step));
        weights += 2.0 * weight;
    }
    return sum / weights;
}

// The picture beneath the veil as it shows through it. The tint keeps the alpha: what is transparent stays so.
fn veiled(pixel: vec2<i32>, sharp: vec4<f32>) -> vec4<f32> {
    let at = vec2<f32>(pixel);
    if any(at < veil.covered.xy) || any(at >= veil.covered.zw) {
        return sharp;
    }
    let soft = veil_smear(smeared, pixel, vec2<i32>(0, 1));
    let tinted = vec4<f32>(mix(soft.rgb, veil.tint.rgb * soft.a, veil.tint.a), soft.a);
    return mix(sharp, tinted, veil.opacity);
}

fn veil_position(pixel: vec2<f32>) -> vec4<f32> {
    return vec4<f32>(pixel / veil.window_size * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
}

@vertex
fn vs_veil(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    return veil_position(vec2<f32>(f32(index & 1u), f32(index >> 1u)) * veil.window_size);
}

@fragment
fn fs_veil_smear(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    return veil_smear(beneath, vec2<i32>(position.xy), vec2<i32>(1, 0));
}

@fragment
fn fs_veil(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(position.xy);
    return veiled(pixel, textureLoad(beneath, pixel, 0));
}

struct Clearing {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) edges: vec4<f32>,
    @location(1) @interpolate(flat) corner_radii: vec4<f32>,
}

@vertex
fn vs_veil_clearing(
    @builtin(vertex_index) index: u32,
    @location(0) edges: vec4<f32>,
    @location(1) corner_radii: vec4<f32>,
) -> Clearing {
    let corner = vec2<f32>(f32(index & 1u), f32(index >> 1u));
    return Clearing(veil_position(mix(edges.xy, edges.zw, corner)), edges, corner_radii);
}

@fragment
fn fs_veil_clearing(in: Clearing) -> @location(0) vec4<f32> {
    let half_size = (in.edges.zw - in.edges.xy) * 0.5;
    let from_center = in.position.xy - in.edges.xy - half_size;
    let left = from_center.x < 0.0;
    let radius = select(
        select(in.corner_radii.z, in.corner_radii.w, left),
        select(in.corner_radii.y, in.corner_radii.x, left),
        from_center.y < 0.0,
    );
    let beyond = abs(from_center) - half_size + radius;
    let distance = length(max(beyond, vec2<f32>(0.0))) + min(max(beyond.x, beyond.y), 0.0) - radius;
    let pixel = vec2<i32>(in.position.xy);
    let sharp = textureLoad(beneath, pixel, 0);
    return mix(veiled(pixel, sharp), sharp, clamp(0.5 - distance, 0.0, 1.0));
}

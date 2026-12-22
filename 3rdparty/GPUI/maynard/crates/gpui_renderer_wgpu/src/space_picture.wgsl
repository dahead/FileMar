// maynard: copies the pictures of the space renderer: a texture into its next smaller level, and
// the finished picture of a space into the window.

@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var source_sampler: sampler;

struct Corner {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_smaller_level(@builtin(vertex_index) index: u32) -> Corner {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return Corner(vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0), uv);
}

@fragment
fn fs_smaller_level(in: Corner) -> @location(0) vec4<f32> {
    return textureSample(source, source_sampler, in.uv);
}

// The picture of a sheet's elements, drawn like a window, as light: the target turns it back into
// sRGB, so that smaller levels are averages of light.
@fragment
fn fs_sheet(in: Corner) -> @location(0) vec4<f32> {
    let drawn = textureSampleLevel(source, source_sampler, in.uv, 0.0);
    let color = drawn.rgb;
    let high = pow((color + 0.055) / 1.055, vec3<f32>(2.4));
    return vec4<f32>(select(high, color / 12.92, color <= vec3<f32>(0.04045)), drawn.a);
}

struct Placement {
    // Origin and size in the window's pixels.
    bounds: vec4<f32>,
    mask: vec4<f32>,
    window_size: vec2<f32>,
    opacity: f32,
    // 1 if the window takes colors already multiplied with their alpha.
    premultiplied: f32,
}

@group(0) @binding(2) var<uniform> placement: Placement;
// What can be seen through, where it was drawn apart; else empty.
@group(0) @binding(3) var front: texture_2d<f32>;

@vertex
fn vs_in_window(@builtin(vertex_index) index: u32) -> Corner {
    let origin = max(placement.bounds.xy, placement.mask.xy);
    let end = min(placement.bounds.xy + placement.bounds.zw, placement.mask.xy + placement.mask.zw);
    let corner = vec2<f32>(f32(index & 1u), f32(index >> 1u));
    let pixel = origin + corner * max(end - origin, vec2<f32>(0.0));
    let at = pixel / placement.window_size * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0);
    // The viewport replaces the depth with that of the draw order.
    return Corner(vec4<f32>(at, 0.0, 1.0), (pixel - placement.bounds.xy) / placement.bounds.zw);
}

@fragment
fn fs_in_window(in: Corner) -> @location(0) vec4<f32> {
    let over = textureSampleLevel(front, source_sampler, in.uv, 0.0);
    let color = over + textureSampleLevel(source, source_sampler, in.uv, 0.0) * (1.0 - over.a);
    let alpha = color.a * placement.opacity;
    let straight = color.rgb / max(color.a, 1e-4);
    return vec4<f32>(select(straight, straight * alpha, placement.premultiplied > 0.5), alpha);
}

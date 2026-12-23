// maynard: draws a three-dimensional space (gpui::space). Lengths are in meters. Colors are linear
// until `on_screen` turns them into what the window shows.

const PI = 3.14159265;
const MAX_PANELS = 4u;

struct Panel {
    center: vec4<f32>,
    half_width: vec4<f32>,
    half_height: vec4<f32>,
    light: vec4<f32>,
}

struct Frame {
    // Space to picture, with the depth being near / distance.
    picture: mat4x4<f32>,
    view: mat4x4<f32>,
    // Space to the sun's view of it.
    sun_view: mat4x4<f32>,
    // w: exposure.
    eye: vec4<f32>,
    // Half the picture's size at a distance of 1, then the picture's size in pixels.
    lens: vec4<f32>,
    // Direction to the sun; w: tangent of its radius, negative without a sun.
    sun: vec4<f32>,
    sun_light: vec4<f32>,
    // Width, height and depth of the sun's view; w: pixels of the shadow map along a side.
    sun_size: vec4<f32>,
    above: vec4<f32>,
    around: vec4<f32>,
    below: vec4<f32>,
    // x: near distance, y: number of panels, z and w: samples of a shadow for what covers the sun
    // and for the soft edge.
    limits: vec4<f32>,
    panels: array<Panel, MAX_PANELS>,
}

struct Object {
    placement: mat4x4<f32>,
    // Columns that turn directions a surface faces.
    facing: mat3x4<f32>,
    // Columns of the textures' placements, x and y each; the offsets are in the last one.
    picture_axes: vec4<f32>,
    relief_axes: vec4<f32>,
    texture_offsets: vec4<f32>,
    // w: depth of the relief.
    color: vec4<f32>,
    // Roughness, metalness, strength and roughness of the coat.
    surface: vec4<f32>,
    // w: 1 if the picture ends at the texture coordinates 0 and 1 instead of repeating.
    glow: vec4<f32>,
    // Opacity, then 0 for something solid, 1 for glass and 2 for haze.
    body: vec4<f32>,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var shadow_map: texture_depth_2d;
@group(0) @binding(2) var shadow_sampler: sampler_comparison;
@group(0) @binding(3) var openness_map: texture_2d<f32>;
@group(0) @binding(4) var surface_sampler: sampler;
// Depths are read as plain numbers, since OpenGL cannot read single texels of a depth texture.
@group(0) @binding(5) var depth_map: texture_2d<f32>;
@group(0) @binding(6) var raw_openness_map: texture_2d<f32>;
// The shadow map once more, for the same reason.
@group(0) @binding(7) var shadow_depths: texture_2d<f32>;

@group(1) @binding(0) var<uniform> object: Object;
@group(1) @binding(1) var picture_map: texture_2d<f32>;
@group(1) @binding(2) var relief_map: texture_2d<f32>;

// --- depth only: the sun's view and the camera's --- //

@vertex
fn vs_shadow_map(@location(0) position: vec3<f32>) -> @builtin(position) vec4<f32> {
    return frame.sun_view * (object.placement * vec4<f32>(position, 1.0));
}

@vertex
fn vs_depth(@location(0) position: vec3<f32>) -> @invariant @builtin(position) vec4<f32> {
    return frame.picture * (object.placement * vec4<f32>(position, 1.0));
}

@fragment
fn fs_nothing() -> @location(0) vec4<f32> {
    return vec4<f32>(0.0);
}

// --- openness: how much of the light from everywhere reaches a place --- //
//
// It changes slowly, so it is found for a picture half as wide and high.

const OPENNESS_RADIUS = 0.30;
const OPENNESS_SAMPLES = 16;
const OPENNESS_TURNS = 7.0;

@vertex
fn vs_whole_picture(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0);
}

fn distance_at(pixel: vec2<i32>) -> f32 {
    let last = vec2<i32>(textureDimensions(depth_map)) - 1;
    let depth = textureLoad(depth_map, clamp(pixel, vec2<i32>(0), last), 0).r;
    return frame.limits.x / max(depth, 1e-6);
}

fn seen_place(pixel: vec2<i32>) -> vec3<f32> {
    let distance = distance_at(pixel);
    let at = (vec2<f32>(pixel) + 0.5) / vec2<f32>(textureDimensions(depth_map)) * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0);
    return vec3<f32>(at * frame.lens.xy * distance, -distance);
}

// The smaller step of the two, so that it does not cross the edge of an object.
fn smaller_step(a: vec3<f32>, b: vec3<f32>) -> vec3<f32> {
    return select(b, a, abs(a.z) < abs(b.z));
}

@fragment
fn fs_openness(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(position.xy);
    if textureLoad(depth_map, pixel, 0).r <= 0.0 {
        return vec4<f32>(1.0);
    }
    let place = seen_place(pixel);
    let right = smaller_step(seen_place(pixel + vec2<i32>(1, 0)) - place, place - seen_place(pixel - vec2<i32>(1, 0)));
    let up = smaller_step(seen_place(pixel - vec2<i32>(0, 1)) - place, place - seen_place(pixel + vec2<i32>(0, 1)));
    let facing = normalize(cross(right, up));

    let height = f32(textureDimensions(depth_map).y);
    let whole_reach = OPENNESS_RADIUS / (-place.z * frame.lens.y) * 0.5 * height;
    let reach = min(whole_reach, 0.25 * height);
    // Sixteen starting angles in blocks of 4 x 4 pixels, which the blur averages again.
    let turn = f32((((pixel.x ^ pixel.y) & 3) << 2u) | (pixel.y & 3)) / 16.0;
    let radius_squared = OPENNESS_RADIUS * OPENNESS_RADIUS;
    var hidden = 0.0;
    for (var i = 0; i < OPENNESS_SAMPLES; i++) {
        let along = (f32(i) + 0.5 + 0.5 * (turn - 0.5)) / f32(OPENNESS_SAMPLES);
        let angle = (along * OPENNESS_TURNS + turn) * 2.0 * PI;
        let offset = vec2<f32>(cos(angle), sin(angle)) * max(along * reach, 1.5);
        let to_sample = seen_place(pixel + vec2<i32>(round(offset))) - place;
        let distance_squared = dot(to_sample, to_sample);
        let rise = dot(to_sample, facing) - 0.0015 * -place.z;
        let nearness = max(radius_squared - distance_squared, 0.0) / radius_squared;
        hidden += nearness * nearness * nearness * max(rise, 0.0) / (distance_squared + 0.0004) * OPENNESS_RADIUS;
    }
    // Close up, the radius is cut off: the samples then stand for that smaller part of it.
    let openness = 1.0 - 1.1 * hidden * (reach / whole_reach) / f32(OPENNESS_SAMPLES);
    return vec4<f32>(clamp(openness, 0.0, 1.0));
}

@fragment
fn fs_smooth_openness(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(position.xy);
    let last = vec2<i32>(textureDimensions(depth_map)) - 1;
    let distance = distance_at(pixel);
    var sum = 0.0;
    var weights = 0.0;
    for (var y = -2; y < 2; y++) {
        for (var x = -2; x < 2; x++) {
            let at = clamp(pixel + vec2<i32>(x, y), vec2<i32>(0), last);
            let weight = max(1.0 - abs(distance_at(at) - distance) / (0.02 * distance), 0.001);
            sum += weight * textureLoad(raw_openness_map, at, 0).r;
            weights += weight;
        }
    }
    return vec4<f32>(sum / weights);
}

// The openness at a pixel of the whole picture, from the four nearest ones of the half as large
// one, leaving out those that belong to something nearer or farther.
fn openness_at(position: vec4<f32>) -> f32 {
    let size = textureDimensions(openness_map);
    let at = position.xy / frame.lens.zw * vec2<f32>(size) - 0.5;
    let first = floor(at);
    let part = at - first;
    let distance = frame.limits.x / position.z;
    var sum = 0.0;
    var weights = 0.0;
    for (var i = 0; i < 4; i++) {
        let corner = vec2<i32>(i & 1, i >> 1u);
        let pixel = clamp(vec2<i32>(first) + corner, vec2<i32>(0), vec2<i32>(size) - 1);
        let near = mix(1.0 - part, part, vec2<f32>(corner));
        let alike = max(1.0 - abs(distance_at(pixel) - distance) / (0.03 * distance), 0.001);
        let weight = (near.x * near.y + 0.01) * alike;
        sum += weight * textureLoad(openness_map, pixel, 0).r;
        weights += weight;
    }
    return sum / weights;
}

// --- surfaces --- //

struct Corner {
    // The same depth as `vs_depth` gives, to the bit.
    @invariant @builtin(position) position: vec4<f32>,
    // Centroid, so that at an object's rim nothing is taken from beyond it.
    @location(0) @interpolate(perspective, centroid) place: vec3<f32>,
    @location(1) @interpolate(perspective, centroid) facing: vec3<f32>,
    @location(2) @interpolate(perspective, centroid) uv: vec2<f32>,
}

@vertex
fn vs_surface(
    @location(0) position: vec3<f32>,
    @location(1) facing: vec3<f32>,
    @location(2) uv: vec2<f32>,
) -> Corner {
    var out: Corner;
    let place = object.placement * vec4<f32>(position, 1.0);
    out.position = frame.picture * place;
    out.place = place.xyz;
    out.facing = (object.facing * facing).xyz;
    out.uv = uv;
    return out;
}

fn on_texture(uv: vec2<f32>, axes: vec4<f32>, offset: vec2<f32>) -> vec2<f32> {
    return axes.xy * uv.x + axes.zw * uv.y + offset;
}

// Points spread evenly over a disk.
fn on_disk(index: i32, count: i32, turn: f32) -> vec2<f32> {
    let angle = f32(index) * 2.39996323 + turn;
    return sqrt((f32(index) + 0.5) / f32(count)) * vec2<f32>(cos(angle), sin(angle));
}

// How far a shadow's soft edge may reach.
const MAX_SOFTNESS = 0.08;

// How much of the sun is visible from `place`, 0 to 1. The farther away what covers it, the softer
// is the shadow's edge.
fn sun_visibility(place: vec3<f32>, facing: vec3<f32>, noise: f32) -> f32 {
    let blocker_samples = i32(frame.limits.z);
    let edge_samples = i32(frame.limits.w);
    let texel = max(frame.sun_size.x, frame.sun_size.y) / frame.sun_size.w;
    let slope = 1.0 - clamp(dot(facing, frame.sun.xyz), 0.0, 1.0);
    let lifted = place + facing * texel * (1.0 + 2.5 * slope);
    let seen = (frame.sun_view * vec4<f32>(lifted, 1.0)).xyz;
    let at = seen.xy * vec2<f32>(0.5, -0.5) + 0.5;
    let per_meter = 1.0 / frame.sun_size.xy;
    let turn = noise * 2.0 * PI;
    let search = min(MAX_SOFTNESS, frame.sun.w * seen.z * frame.sun_size.z) + texel;

    var blockers = 0.0;
    var blocker_depth = 0.0;
    for (var i = 0; i < blocker_samples; i++) {
        let offset = on_disk(i, blocker_samples, turn) * search;
        let pixel = vec2<i32>((at + offset * per_meter) * frame.sun_size.w);
        let depth = textureLoad(shadow_depths, clamp(pixel, vec2<i32>(0), vec2<i32>(i32(frame.sun_size.w) - 1)), 0).r;
        // A tilted surface must not cover itself.
        let own = length(offset) * 0.6 / frame.sun_size.z;
        if depth < seen.z - own - 0.5 * texel / frame.sun_size.z {
            blockers += 1.0;
            blocker_depth += depth;
        }
    }
    if blockers == 0.0 {
        return 1.0;
    }
    if blockers == f32(blocker_samples) {
        // The soft edge is never wider than the search, so this place lies behind it.
        return 0.0;
    }
    let gap = (seen.z - blocker_depth / blockers) * frame.sun_size.z;
    let softness = clamp(gap * frame.sun.w, 1.2 * texel, MAX_SOFTNESS);
    var visible = 0.0;
    for (var i = 0; i < edge_samples; i++) {
        let offset = on_disk(i, edge_samples, turn) * softness;
        let bias = (0.3 * texel + length(offset) * 0.25 * slope) / frame.sun_size.z;
        visible += textureSampleCompareLevel(shadow_map, shadow_sampler, at + offset * per_meter, seen.z - bias);
    }
    return visible / f32(edge_samples);
}

fn mirrored_share(f0: vec3<f32>, cosine: f32) -> vec3<f32> {
    return f0 + (1.0 - f0) * pow(clamp(1.0 - cosine, 0.0, 1.0), 5.0);
}

// The sun's highlight (GGX), as a factor of its light.
fn highlight(facing: vec3<f32>, to_eye: vec3<f32>, to_sun: vec3<f32>, roughness: f32) -> f32 {
    let halfway = normalize(to_eye + to_sun);
    let a = roughness * roughness;
    let a2 = a * a;
    let n_h = clamp(dot(facing, halfway), 0.0, 1.0);
    let n_v = max(dot(facing, to_eye), 1e-4);
    let n_l = clamp(dot(facing, to_sun), 0.0, 1.0);
    let d = (n_h * a2 - n_h) * n_h + 1.0;
    let spread = a2 / (PI * d * d);
    let masking = 0.5 / (n_l * sqrt(n_v * n_v * (1.0 - a2) + a2) + n_v * sqrt(n_l * n_l * (1.0 - a2) + a2) + 1e-5);
    // The sun is no point: without a limit a mirror would show a spot of endless brightness.
    return min(spread * masking * PI, 60.0) * n_l;
}

fn diffuse_surroundings(facing: vec3<f32>) -> vec3<f32> {
    let up = 0.5 + 0.5 * facing.y;
    let above = up * up;
    let below = (1.0 - up) * (1.0 - up);
    return frame.above.rgb * above + frame.below.rgb * below + frame.around.rgb * (1.0 - above - below);
}

// The share of a panel's light that reaches a matte surface: the area it covers of what the surface
// faces.
fn panel_share(panel: Panel, place: vec3<f32>, facing: vec3<f32>) -> f32 {
    let front = cross(panel.half_width.xyz, panel.half_height.xyz);
    let middle = panel.center.xyz - place;
    if dot(middle, front) >= 0.0 {
        return 0.0;
    }
    let w = panel.half_width.xyz;
    let h = panel.half_height.xyz;
    var corners = array<vec3<f32>, 4>(
        normalize(middle - w - h), normalize(middle + w - h),
        normalize(middle + w + h), normalize(middle - w + h));
    var sum = 0.0;
    for (var i = 0; i < 4; i++) {
        let a = corners[i];
        let b = corners[(i + 1) & 3];
        let across = cross(a, b);
        sum -= acos(clamp(dot(a, b), -0.9999, 0.9999)) * dot(across, facing) / max(length(across), 1e-5);
    }
    return max(sum / (2.0 * PI), 0.0);
}

// What a surface of this roughness mirrors when looked at along `direction`.
fn mirrored_surroundings(place: vec3<f32>, direction: vec3<f32>, roughness: f32) -> vec3<f32> {
    let blur = 0.25 + 0.75 * roughness;
    let above = smoothstep(0.45 - blur, 0.45 + blur, direction.y);
    let below = smoothstep(0.45 - blur, 0.45 + blur, -direction.y);
    var light = mix(mix(frame.around.rgb, frame.above.rgb, above), frame.below.rgb, below);
    for (var i = 0u; i < u32(frame.limits.y); i++) {
        let panel = frame.panels[i];
        let w = panel.half_width.xyz;
        let h = panel.half_height.xyz;
        let front = cross(w, h);
        let towards = dot(direction, front);
        let distance = dot(panel.center.xyz - place, front) / min(towards, -1e-6);
        if towards < 0.0 && distance > 0.0 {
            let hit = place + direction * distance - panel.center.xyz;
            let at = abs(vec2<f32>(dot(hit, w) / dot(w, w), dot(hit, h) / dot(h, h)));
            let soft = vec2<f32>(0.02) + roughness * roughness * distance * 1.6 / vec2<f32>(length(w), length(h));
            let cover = 1.0 - smoothstep(1.0 - soft, 1.0 + soft, at);
            light = mix(light, panel.light.rgb, cover.x * cover.y);
        }
    }
    return light;
}

// The part of mirrored surroundings that reaches the eye (Karis' fit of the split sum).
fn mirrored_part(f0: vec3<f32>, roughness: f32, cosine: f32) -> vec3<f32> {
    let r = roughness * vec4<f32>(-1.0, -0.0275, -0.572, 0.022) + vec4<f32>(1.0, 0.0425, 1.04, -0.04);
    let a = min(r.x * r.x, exp2(-9.28 * cosine)) * r.x + r.y;
    return f0 * (-1.04 * a + r.z) + (1.04 * a + r.w);
}

const EDGE_ON = 0.2;

// Bright colors keep their hue and fade towards white (Khronos' PBR Neutral), then sRGB.
fn on_screen(light: vec3<f32>) -> vec3<f32> {
    let start = 0.8 - 0.04;
    let lowest = min(light.r, min(light.g, light.b));
    let offset = select(0.04, lowest - 6.25 * lowest * lowest, lowest < 0.08);
    var color = light - offset;
    let peak = max(color.r, max(color.g, color.b));
    if peak >= start {
        let room = 1.0 - start;
        let new_peak = 1.0 - room * room / (peak + room - start);
        color *= new_peak / peak;
        color = mix(color, vec3<f32>(new_peak), 1.0 - 1.0 / (0.15 * (peak - new_peak) + 1.0));
    }
    let high = 1.055 * pow(max(color, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(high, color * 12.92, color < vec3<f32>(0.0031308));
}

@fragment
fn fs_surface(in: Corner, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let is_glass = object.body.y == 1.0;
    let is_haze = object.body.y == 2.0;
    let picture_uv = on_texture(in.uv, object.picture_axes, object.texture_offsets.xy);
    // Half a pixel within, so that nothing of the opposite edge is mixed in.
    let picture_edge = 0.5 / vec2<f32>(textureDimensions(picture_map));
    let is_sheet = object.glow.w > 0.5;
    var picture = textureSample(picture_map, surface_sampler,
        select(picture_uv, clamp(picture_uv, picture_edge, 1.0 - picture_edge), is_sheet));
    if is_sheet && (is_glass || is_haze) {
        // What is drawn on a sheet was multiplied with its alpha on the screen, not as light.
        picture = vec4<f32>(picture.rgb / pow(max(picture.a, 1e-3), 2.2), picture.a);
    }
    let relief_uv = on_texture(in.uv, object.relief_axes, object.texture_offsets.zw);
    let relief = textureSample(relief_map, surface_sampler, relief_uv).xyz * 2.0 - 1.0;
    let place_x = dpdx(in.place);
    let place_y = dpdy(in.place);
    let uv_x = dpdx(relief_uv);
    let uv_y = dpdy(relief_uv);

    // Haze has no surface: it takes the light as if it always faced the sun.
    let base_facing = select(normalize(in.facing) * select(-1.0, 1.0, front), frame.sun.xyz, is_haze);
    // The texture's directions on the surface, from how both change between pixels.
    let across_x = cross(base_facing, place_x);
    let across_y = cross(place_y, base_facing);
    let tangent = across_y * uv_x.x + across_x * uv_y.x;
    let bitangent = across_y * uv_x.y + across_x * uv_y.y;
    let longest = max(dot(tangent, tangent), dot(bitangent, bitangent));
    let scale = select(0.0, inverseSqrt(longest), longest > 0.0);
    // Pictures run downwards, normal maps point their green upwards.
    let bend = vec2<f32>(relief.x, -relief.y) * object.color.w;
    let bent_facing = normalize(tangent * scale * bend.x + bitangent * scale * bend.y + base_facing * max(relief.z, 0.05));

    let facing = select(bent_facing, base_facing, is_haze);

    // Curves smaller than a pixel spread highlights instead of flickering.
    let turn_x = dpdx(facing);
    let turn_y = dpdy(facing);
    let curve = min(0.5 * (dot(turn_x, turn_x) + dot(turn_y, turn_y)), 0.18);
    let roughness = sqrt(sqrt(clamp(pow(max(object.surface.x, 0.045), 4.0) + curve, 0.0, 1.0)));
    let coat_roughness = sqrt(sqrt(clamp(pow(max(object.surface.w, 0.045), 4.0) + curve, 0.0, 1.0)));

    let albedo = picture.rgb * object.color.rgb;
    let metalness = object.surface.y;
    let opacity = object.body.x;
    let matte = albedo * (1.0 - metalness) * opacity;
    let f0 = select(mix(vec3<f32>(0.04), albedo, metalness), vec3<f32>(0.0), is_haze);
    let to_eye = normalize(frame.eye.xyz - in.place);
    // Seen edge-on, a surface mirrors only what lies right behind it, which is not known here. The
    // guess would draw dark outlines, so it is held back.
    let n_v = clamp(dot(facing, to_eye), EDGE_ON, 1.0);
    let coat_n_v = clamp(dot(base_facing, to_eye), EDGE_ON, 1.0);

    // How open a place is, is only known for what is solid.
    let openness = select(openness_at(in.position), 1.0, is_glass || is_haze);
    // Light thrown back by the surface's own color brightens its corners.
    let open = max(vec3<f32>(openness), openness * ((openness * (2.0404 * albedo - 0.3324)
        + (-4.7951 * albedo + 0.6417)) * openness + (2.7552 * albedo + 0.6903)));
    let mirror_open = clamp(pow(n_v + openness, exp2(-16.0 * roughness - 1.0)) - 1.0 + openness, 0.0, 1.0);

    var diffuse = diffuse_surroundings(facing);
    for (var i = 0u; i < u32(frame.limits.y); i++) {
        diffuse += frame.panels[i].light.rgb * panel_share(frame.panels[i], in.place, facing);
    }
    var color = matte * diffuse * open;
    let mirrored = reflect(-to_eye, facing);
    let surface_part = select(mirrored_part(f0, roughness, n_v), vec3<f32>(0.0), is_haze);
    color += mirrored_surroundings(in.place, mirrored, roughness) * surface_part * mirror_open;

    let coat = object.surface.z;
    let coat_mirrored = reflect(-to_eye, base_facing);
    let coat_part = mirrored_part(vec3<f32>(0.04), coat_roughness, coat_n_v);
    var coat_light = mirrored_surroundings(in.place, coat_mirrored, coat_roughness) * coat_part * mirror_open;

    let n_l = clamp(dot(facing, frame.sun.xyz), 0.0, 1.0);
    // Interleaved gradient noise turns the sample pattern from pixel to pixel.
    let noise = fract(52.9829189 * fract(dot(floor(in.position.xy), vec2<f32>(0.06711056, 0.00583715))));
    if frame.sun.w >= 0.0 && n_l > 0.0 && dot(base_facing, frame.sun.xyz) > 0.0 {
        let light = frame.sun_light.rgb * sun_visibility(in.place, base_facing, noise);
        let halfway_cosine = clamp(dot(to_eye, normalize(to_eye + frame.sun.xyz)), 0.0, 1.0);
        let shine = select(mirrored_share(f0, halfway_cosine) * highlight(facing, to_eye, frame.sun.xyz, roughness), vec3<f32>(0.0), is_haze);
        color += light * (matte * n_l + shine);
        coat_light += light * mirrored_share(vec3<f32>(0.04), halfway_cosine) * highlight(base_facing, to_eye, frame.sun.xyz, coat_roughness);
    }
    color += picture.rgb * object.glow.rgb;
    color = color * (1.0 - coat * coat_part) + coat * coat_light;

    if is_glass || is_haze {
        // What the surface mirrors is missing in what comes through, and a highlight covers it.
        let mirrored_most = max(surface_part.r, max(surface_part.g, surface_part.b));
        let bright = color * frame.eye.w;
        let brightest = min(max(bright.r, max(bright.g, bright.b)), 1.0);
        let covered = max(opacity + (1.0 - opacity) * mirrored_most, select(0.0, brightest, is_glass));
        // The window mixes colors as they are on the screen, so the light is taken as if it came
        // from a surface that covers everything, and thinned out afterwards.
        let seen = on_screen(bright / max(covered, 1e-4)) + (noise - 0.5) / 255.0;
        return vec4<f32>(seen, 1.0) * covered * picture.a;
    }
    // Less than one step of brightness of noise hides bands in soft gradients.
    return vec4<f32>(on_screen(color * frame.eye.w) + (noise - 0.5) / 255.0, 1.0);
}

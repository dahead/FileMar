// maynard: draws a three-dimensional space (gpui::space), just like the WGPU renderer's shaders of
// the same names, and lays its picture into the window. Lengths are in meters. Colors are linear
// until `on_screen` turns them into what the window shows.
//
// The build script appends this file to shaders.metal, so both share one library.

constant float SPACE_PI = 3.14159265;
constant uint MAX_PANELS = 4;

struct SpacePanel {
  float4 center;
  float4 half_width;
  float4 half_height;
  float4 light;
};

// `FrameValues` in gpui::space.
struct SpaceFrame {
  // Space to picture, with the depth being near / distance.
  float4x4 picture;
  float4x4 view;
  // Space to the sun's view of it.
  float4x4 sun_view;
  // w: exposure.
  float4 eye;
  // Half the picture's size at a distance of 1, then the picture's size in pixels.
  float4 lens;
  // Direction to the sun; w: tangent of its radius, negative without a sun.
  float4 sun;
  float4 sun_light;
  // Width, height and depth of the sun's view; w: pixels of the shadow map along a side.
  float4 sun_size;
  float4 above;
  float4 around;
  float4 below;
  // x: near distance, y: number of panels, z and w: samples of a shadow for what covers the sun
  // and for the soft edge.
  float4 limits;
  SpacePanel panels[MAX_PANELS];
};

// `ObjectValues` in gpui::space.
struct SpaceObject {
  float4x4 placement;
  // Columns that turn directions a surface faces.
  float4 facing[3];
  // Columns of the textures' placements, x and y each; the offsets are in the last one.
  float4 picture_axes;
  float4 relief_axes;
  float4 texture_offsets;
  // w: depth of the relief.
  float4 color;
  // Roughness, metalness, strength and roughness of the coat.
  float4 surface;
  // w: 1 if the picture ends at the texture coordinates 0 and 1 instead of repeating.
  float4 glow;
  // Opacity, then 0 for something solid, 1 for glass and 2 for haze.
  float4 body;
};

// `Vertex` in gpui::space.
struct SpaceVertex {
  packed_float3 position;
  packed_float3 normal;
  packed_float2 uv;
};

static int2 size_of(depth2d<float> map) {
  return int2(map.get_width(), map.get_height());
}

// --- depth only: the sun's view and the camera's --- //

struct SpaceDepthCorner {
  float4 position [[position, invariant]];
};

vertex SpaceDepthCorner space_shadow_map_vertex(
    uint index [[vertex_id]],
    constant SpaceFrame &frame [[buffer(SpaceInputIndex_Frame)]],
    constant SpaceObject &object [[buffer(SpaceInputIndex_Object)]],
    const device SpaceVertex *corners [[buffer(SpaceInputIndex_Corners)]]) {
  float4 place = object.placement * float4(float3(corners[index].position), 1.0);
  return {frame.sun_view * place};
}

// `invariant`, so that `space_surface_vertex` gives the same depth to the bit.
vertex SpaceDepthCorner space_depth_vertex(
    uint index [[vertex_id]],
    constant SpaceFrame &frame [[buffer(SpaceInputIndex_Frame)]],
    constant SpaceObject &object [[buffer(SpaceInputIndex_Object)]],
    const device SpaceVertex *corners [[buffer(SpaceInputIndex_Corners)]]) {
  float4 place = object.placement * float4(float3(corners[index].position), 1.0);
  return {frame.picture * place};
}

// --- openness: how much of the light from everywhere reaches a place --- //
//
// It changes slowly, so it is found for a picture half as wide and high.

constant float OPENNESS_RADIUS = 0.30;
constant int OPENNESS_SAMPLES = 16;
constant float OPENNESS_TURNS = 7.0;

struct SpaceWholePicture {
  float4 position [[position]];
};

vertex SpaceWholePicture space_whole_picture_vertex(uint index [[vertex_id]]) {
  float2 corner = float2((index << 1) & 2, index & 2);
  return {float4(corner * 2.0 - 1.0, 0.0, 1.0)};
}

static float distance_at(constant SpaceFrame &frame, depth2d<float> depth_map, int2 pixel) {
  int2 last = size_of(depth_map) - 1;
  float depth = depth_map.read(uint2(clamp(pixel, int2(0), last)));
  return frame.limits.x / max(depth, 1e-6);
}

static float3 seen_place(constant SpaceFrame &frame, depth2d<float> depth_map, int2 pixel) {
  float distance = distance_at(frame, depth_map, pixel);
  float2 at = (float2(pixel) + 0.5) / float2(size_of(depth_map)) * float2(2.0, -2.0) + float2(-1.0, 1.0);
  return float3(at * frame.lens.xy * distance, -distance);
}

// The smaller step of the two, so that it does not cross the edge of an object.
static float3 smaller_step(float3 a, float3 b) {
  return abs(a.z) < abs(b.z) ? a : b;
}

fragment float space_openness_fragment(
    SpaceWholePicture input [[stage_in]],
    constant SpaceFrame &frame [[buffer(SpaceInputIndex_Frame)]],
    depth2d<float> depth_map [[texture(SpaceTextureIndex_Depths)]]) {
  int2 pixel = int2(input.position.xy);
  if (depth_map.read(uint2(pixel)) <= 0.0) {
    return 1.0;
  }
  float3 place = seen_place(frame, depth_map, pixel);
  float3 right = smaller_step(seen_place(frame, depth_map, pixel + int2(1, 0)) - place,
                              place - seen_place(frame, depth_map, pixel - int2(1, 0)));
  float3 up = smaller_step(seen_place(frame, depth_map, pixel - int2(0, 1)) - place,
                           place - seen_place(frame, depth_map, pixel + int2(0, 1)));
  float3 facing = normalize(cross(right, up));

  float height = float(size_of(depth_map).y);
  float whole_reach = OPENNESS_RADIUS / (-place.z * frame.lens.y) * 0.5 * height;
  float reach = min(whole_reach, 0.25 * height);
  // Sixteen starting angles in blocks of 4 x 4 pixels, which the blur averages again.
  float turn = float((((pixel.x ^ pixel.y) & 3) << 2) | (pixel.y & 3)) / 16.0;
  float radius_squared = OPENNESS_RADIUS * OPENNESS_RADIUS;
  float hidden = 0.0;
  for (int i = 0; i < OPENNESS_SAMPLES; i++) {
    float along = (float(i) + 0.5 + 0.5 * (turn - 0.5)) / float(OPENNESS_SAMPLES);
    float angle = (along * OPENNESS_TURNS + turn) * 2.0 * SPACE_PI;
    float2 offset = float2(cos(angle), sin(angle)) * max(along * reach, 1.5);
    float3 to_sample = seen_place(frame, depth_map, pixel + int2(rint(offset))) - place;
    float distance_squared = dot(to_sample, to_sample);
    float rise = dot(to_sample, facing) - 0.0015 * -place.z;
    float nearness = max(radius_squared - distance_squared, 0.0) / radius_squared;
    hidden += nearness * nearness * nearness * max(rise, 0.0) / (distance_squared + 0.0004) * OPENNESS_RADIUS;
  }
  // Close up, the radius is cut off: the samples then stand for that smaller part of it.
  return saturate(1.0 - 1.1 * hidden * (reach / whole_reach) / float(OPENNESS_SAMPLES));
}

fragment float space_smooth_openness_fragment(
    SpaceWholePicture input [[stage_in]],
    constant SpaceFrame &frame [[buffer(SpaceInputIndex_Frame)]],
    depth2d<float> depth_map [[texture(SpaceTextureIndex_Depths)]],
    texture2d<float> raw_openness_map [[texture(SpaceTextureIndex_Openness)]]) {
  int2 pixel = int2(input.position.xy);
  int2 last = size_of(depth_map) - 1;
  float distance = distance_at(frame, depth_map, pixel);
  float sum = 0.0;
  float weights = 0.0;
  for (int y = -2; y < 2; y++) {
    for (int x = -2; x < 2; x++) {
      int2 at = clamp(pixel + int2(x, y), int2(0), last);
      float weight = max(1.0 - abs(distance_at(frame, depth_map, at) - distance) / (0.02 * distance), 0.001);
      sum += weight * raw_openness_map.read(uint2(at)).r;
      weights += weight;
    }
  }
  return sum / weights;
}

// The openness at a pixel of the whole picture, from the four nearest ones of the half as large
// one, leaving out those that belong to something nearer or farther.
static float openness_at(constant SpaceFrame &frame, depth2d<float> depth_map,
                         texture2d<float> openness_map, float4 position) {
  int2 size = int2(openness_map.get_width(), openness_map.get_height());
  float2 at = position.xy / frame.lens.zw * float2(size) - 0.5;
  float2 first = floor(at);
  float2 part = at - first;
  float distance = frame.limits.x / position.z;
  float sum = 0.0;
  float weights = 0.0;
  for (int i = 0; i < 4; i++) {
    int2 corner = int2(i & 1, i >> 1);
    int2 pixel = clamp(int2(first) + corner, int2(0), size - 1);
    float2 near = mix(1.0 - part, part, float2(corner));
    float alike = max(1.0 - abs(distance_at(frame, depth_map, pixel) - distance) / (0.03 * distance), 0.001);
    float weight = (near.x * near.y + 0.01) * alike;
    sum += weight * openness_map.read(uint2(pixel)).r;
    weights += weight;
  }
  return sum / weights;
}

// --- surfaces --- //

struct SpaceCorner {
  float4 position [[position, invariant]];
  // Centroid, so that at an object's rim nothing is taken from beyond it.
  float3 place [[centroid_perspective]];
  float3 facing [[centroid_perspective]];
  float2 uv [[centroid_perspective]];
};

vertex SpaceCorner space_surface_vertex(
    uint index [[vertex_id]],
    constant SpaceFrame &frame [[buffer(SpaceInputIndex_Frame)]],
    constant SpaceObject &object [[buffer(SpaceInputIndex_Object)]],
    const device SpaceVertex *corners [[buffer(SpaceInputIndex_Corners)]]) {
  float3 facing = corners[index].normal;
  float4 place = object.placement * float4(float3(corners[index].position), 1.0);
  SpaceCorner corner;
  corner.position = frame.picture * place;
  corner.place = place.xyz;
  corner.facing = object.facing[0].xyz * facing.x + object.facing[1].xyz * facing.y + object.facing[2].xyz * facing.z;
  corner.uv = corners[index].uv;
  return corner;
}

static float2 on_texture(float2 uv, float4 axes, float2 offset) {
  return axes.xy * uv.x + axes.zw * uv.y + offset;
}

// Points spread evenly over a disk.
static float2 on_disk(int index, int count, float turn) {
  float angle = float(index) * 2.39996323 + turn;
  return sqrt((float(index) + 0.5) / float(count)) * float2(cos(angle), sin(angle));
}

// How far a shadow's soft edge may reach.
constant float MAX_SOFTNESS = 0.08;

// How much of the sun is visible from `place`, 0 to 1. The farther away what covers it, the softer
// is the shadow's edge.
static float sun_visibility(constant SpaceFrame &frame, depth2d<float> shadow_map,
                            float3 place, float3 facing, float noise) {
  constexpr sampler shadow_sampler(coord::normalized, address::clamp_to_edge, filter::linear,
                                   mip_filter::none, compare_func::less_equal);
  int blocker_samples = int(frame.limits.z);
  int edge_samples = int(frame.limits.w);
  float texel = max(frame.sun_size.x, frame.sun_size.y) / frame.sun_size.w;
  float slope = 1.0 - saturate(dot(facing, frame.sun.xyz));
  float3 lifted = place + facing * texel * (1.0 + 2.5 * slope);
  float3 seen = (frame.sun_view * float4(lifted, 1.0)).xyz;
  float2 at = seen.xy * float2(0.5, -0.5) + 0.5;
  float2 per_meter = 1.0 / frame.sun_size.xy;
  float turn = noise * 2.0 * SPACE_PI;
  float search = min(MAX_SOFTNESS, frame.sun.w * seen.z * frame.sun_size.z) + texel;
  int last = int(frame.sun_size.w) - 1;

  float blockers = 0.0;
  float blocker_depth = 0.0;
  for (int i = 0; i < blocker_samples; i++) {
    float2 offset = on_disk(i, blocker_samples, turn) * search;
    int2 pixel = int2((at + offset * per_meter) * frame.sun_size.w);
    float depth = shadow_map.read(uint2(clamp(pixel, int2(0), int2(last))));
    // A tilted surface must not cover itself.
    float own = length(offset) * 0.6 / frame.sun_size.z;
    if (depth < seen.z - own - 0.5 * texel / frame.sun_size.z) {
      blockers += 1.0;
      blocker_depth += depth;
    }
  }
  if (blockers == 0.0) {
    return 1.0;
  }
  if (blockers == float(blocker_samples)) {
    // The soft edge is never wider than the search, so this place lies behind it.
    return 0.0;
  }
  float gap = (seen.z - blocker_depth / blockers) * frame.sun_size.z;
  float softness = clamp(gap * frame.sun.w, 1.2 * texel, MAX_SOFTNESS);
  float visible = 0.0;
  for (int i = 0; i < edge_samples; i++) {
    float2 offset = on_disk(i, edge_samples, turn) * softness;
    float bias = (0.3 * texel + length(offset) * 0.25 * slope) / frame.sun_size.z;
    visible += shadow_map.sample_compare(shadow_sampler, at + offset * per_meter, seen.z - bias, level(0));
  }
  return visible / float(edge_samples);
}

static float3 mirrored_share(float3 f0, float cosine) {
  return f0 + (1.0 - f0) * pow(saturate(1.0 - cosine), 5.0);
}

// The sun's highlight (GGX), as a factor of its light.
static float highlight(float3 facing, float3 to_eye, float3 to_sun, float roughness) {
  float3 halfway = normalize(to_eye + to_sun);
  float a = roughness * roughness;
  float a2 = a * a;
  float n_h = saturate(dot(facing, halfway));
  float n_v = max(dot(facing, to_eye), 1e-4);
  float n_l = saturate(dot(facing, to_sun));
  float d = (n_h * a2 - n_h) * n_h + 1.0;
  float spread = a2 / (SPACE_PI * d * d);
  float masking = 0.5 / (n_l * sqrt(n_v * n_v * (1.0 - a2) + a2) + n_v * sqrt(n_l * n_l * (1.0 - a2) + a2) + 1e-5);
  // The sun is no point: without a limit a mirror would show a spot of endless brightness.
  return min(spread * masking * SPACE_PI, 60.0) * n_l;
}

static float3 diffuse_surroundings(constant SpaceFrame &frame, float3 facing) {
  float up = 0.5 + 0.5 * facing.y;
  float above = up * up;
  float below = (1.0 - up) * (1.0 - up);
  return frame.above.rgb * above + frame.below.rgb * below + frame.around.rgb * (1.0 - above - below);
}

// The share of a panel's light that reaches a matte surface: the area it covers of what the surface
// faces.
static float panel_share(constant SpacePanel &panel, float3 place, float3 facing) {
  float3 w = panel.half_width.xyz;
  float3 h = panel.half_height.xyz;
  float3 middle = panel.center.xyz - place;
  if (dot(middle, cross(w, h)) >= 0.0) {
    return 0.0;
  }
  float3 corners[4] = {
    normalize(middle - w - h), normalize(middle + w - h),
    normalize(middle + w + h), normalize(middle - w + h)
  };
  float sum = 0.0;
  for (int i = 0; i < 4; i++) {
    float3 a = corners[i];
    float3 b = corners[(i + 1) & 3];
    float3 across = cross(a, b);
    sum -= acos(clamp(dot(a, b), -0.9999, 0.9999)) * dot(across, facing) / max(length(across), 1e-5);
  }
  return max(sum / (2.0 * SPACE_PI), 0.0);
}

// What a surface of this roughness mirrors when looked at along `direction`.
static float3 mirrored_surroundings(constant SpaceFrame &frame, float3 place, float3 direction, float roughness) {
  float blur = 0.25 + 0.75 * roughness;
  float above = smoothstep(0.45 - blur, 0.45 + blur, direction.y);
  float below = smoothstep(0.45 - blur, 0.45 + blur, -direction.y);
  float3 light = mix(mix(frame.around.rgb, frame.above.rgb, above), frame.below.rgb, below);
  for (uint i = 0; i < uint(frame.limits.y); i++) {
    constant SpacePanel &panel = frame.panels[i];
    float3 w = panel.half_width.xyz;
    float3 h = panel.half_height.xyz;
    float3 front = cross(w, h);
    float towards = dot(direction, front);
    float distance = dot(panel.center.xyz - place, front) / min(towards, -1e-6);
    if (towards < 0.0 && distance > 0.0) {
      float3 hit = place + direction * distance - panel.center.xyz;
      float2 at = abs(float2(dot(hit, w) / dot(w, w), dot(hit, h) / dot(h, h)));
      float2 soft = 0.02 + roughness * roughness * distance * 1.6 / float2(length(w), length(h));
      float2 cover = 1.0 - smoothstep(1.0 - soft, 1.0 + soft, at);
      light = mix(light, panel.light.rgb, cover.x * cover.y);
    }
  }
  return light;
}

// The part of mirrored surroundings that reaches the eye (Karis' fit of the split sum).
static float3 mirrored_part(float3 f0, float roughness, float cosine) {
  float4 r = roughness * float4(-1.0, -0.0275, -0.572, 0.022) + float4(1.0, 0.0425, 1.04, -0.04);
  float a = min(r.x * r.x, exp2(-9.28 * cosine)) * r.x + r.y;
  return f0 * (-1.04 * a + r.z) + (1.04 * a + r.w);
}

constant float EDGE_ON = 0.2;

// Bright colors keep their hue and fade towards white (Khronos' PBR Neutral), then sRGB.
static float3 on_screen(float3 light) {
  float start = 0.8 - 0.04;
  float lowest = min(light.r, min(light.g, light.b));
  float offset = lowest < 0.08 ? lowest - 6.25 * lowest * lowest : 0.04;
  float3 color = light - offset;
  float peak = max(color.r, max(color.g, color.b));
  if (peak >= start) {
    float room = 1.0 - start;
    float new_peak = 1.0 - room * room / (peak + room - start);
    color *= new_peak / peak;
    color = mix(color, float3(new_peak), 1.0 - 1.0 / (0.15 * (peak - new_peak) + 1.0));
  }
  float3 high = 1.055 * pow(max(color, 0.0), 1.0 / 2.4) - 0.055;
  return select(high, color * 12.92, color < 0.0031308);
}

fragment float4 space_surface_fragment(
    SpaceCorner corner [[stage_in]],
    bool front [[front_facing]],
    constant SpaceFrame &frame [[buffer(SpaceInputIndex_Frame)]],
    constant SpaceObject &object [[buffer(SpaceInputIndex_Object)]],
    texture2d<float> picture_map [[texture(SpaceTextureIndex_Picture)]],
    texture2d<float> relief_map [[texture(SpaceTextureIndex_Relief)]],
    depth2d<float> shadow_map [[texture(SpaceTextureIndex_Shadows)]],
    texture2d<float> openness_map [[texture(SpaceTextureIndex_Openness)]],
    depth2d<float> depth_map [[texture(SpaceTextureIndex_Depths)]],
    sampler surface_sampler [[sampler(0)]]) {
  bool is_glass = object.body.y == 1.0;
  bool is_haze = object.body.y == 2.0;
  float2 picture_uv = on_texture(corner.uv, object.picture_axes, object.texture_offsets.xy);
  // Half a pixel within, so that nothing of the opposite edge is mixed in.
  float2 picture_edge = 0.5 / float2(picture_map.get_width(), picture_map.get_height());
  bool is_sheet = object.glow.w > 0.5;
  float4 picture_texel = picture_map.sample(surface_sampler,
      is_sheet ? clamp(picture_uv, picture_edge, 1.0 - picture_edge) : picture_uv);
  if (is_sheet && (is_glass || is_haze)) {
    // What is drawn on a sheet was multiplied with its alpha on the screen, not as light.
    picture_texel.rgb /= pow(max(picture_texel.a, 1e-3), 2.2);
  }
  float3 picture = picture_texel.rgb;
  float2 relief_uv = on_texture(corner.uv, object.relief_axes, object.texture_offsets.zw);
  float3 relief = relief_map.sample(surface_sampler, relief_uv).xyz * 2.0 - 1.0;
  float3 place_x = dfdx(corner.place);
  float3 place_y = dfdy(corner.place);
  float2 uv_x = dfdx(relief_uv);
  float2 uv_y = dfdy(relief_uv);

  // Haze has no surface: it takes the light as if it always faced the sun.
  float3 base_facing = is_haze ? frame.sun.xyz : normalize(corner.facing) * (front ? 1.0 : -1.0);
  // The texture's directions on the surface, from how both change between pixels.
  float3 across_x = cross(base_facing, place_x);
  float3 across_y = cross(place_y, base_facing);
  float3 tangent = across_y * uv_x.x + across_x * uv_y.x;
  float3 bitangent = across_y * uv_x.y + across_x * uv_y.y;
  float longest = max(dot(tangent, tangent), dot(bitangent, bitangent));
  float scale = longest > 0.0 ? rsqrt(longest) : 0.0;
  // Pictures run downwards, normal maps point their green upwards.
  float2 bend = float2(relief.x, -relief.y) * object.color.w;
  float3 bent_facing = normalize(tangent * scale * bend.x + bitangent * scale * bend.y + base_facing * max(relief.z, 0.05));

  float3 facing = is_haze ? base_facing : bent_facing;

  // Curves smaller than a pixel spread highlights instead of flickering.
  float3 turn_x = dfdx(facing);
  float3 turn_y = dfdy(facing);
  float curve = min(0.5 * (dot(turn_x, turn_x) + dot(turn_y, turn_y)), 0.18);
  float roughness = sqrt(sqrt(saturate(pow(max(object.surface.x, 0.045), 4.0) + curve)));
  float coat_roughness = sqrt(sqrt(saturate(pow(max(object.surface.w, 0.045), 4.0) + curve)));

  float3 albedo = picture * object.color.rgb;
  float metalness = object.surface.y;
  float opacity = object.body.x;
  float3 matte = albedo * (1.0 - metalness) * opacity;
  float3 f0 = is_haze ? float3(0.0) : mix(float3(0.04), albedo, metalness);
  float3 to_eye = normalize(frame.eye.xyz - corner.place);
  // Seen edge-on, a surface mirrors only what lies right behind it, which is not known here. The
  // guess would draw dark outlines, so it is held back.
  float n_v = clamp(dot(facing, to_eye), EDGE_ON, 1.0);
  float coat_n_v = clamp(dot(base_facing, to_eye), EDGE_ON, 1.0);

  // How open a place is, is only known for what is solid.
  float openness = is_glass || is_haze ? 1.0 : openness_at(frame, depth_map, openness_map, corner.position);
  // Light thrown back by the surface's own color brightens its corners.
  float3 open = max(openness, openness * ((openness * (2.0404 * albedo - 0.3324)
      + (-4.7951 * albedo + 0.6417)) * openness + (2.7552 * albedo + 0.6903)));
  float mirror_open = saturate(pow(abs(n_v + openness), exp2(-16.0 * roughness - 1.0)) - 1.0 + openness);

  float3 diffuse = diffuse_surroundings(frame, facing);
  for (uint i = 0; i < uint(frame.limits.y); i++) {
    diffuse += frame.panels[i].light.rgb * panel_share(frame.panels[i], corner.place, facing);
  }
  float3 color = matte * diffuse * open;
  float3 mirrored = reflect(-to_eye, facing);
  float3 surface_part = is_haze ? float3(0.0) : mirrored_part(f0, roughness, n_v);
  color += mirrored_surroundings(frame, corner.place, mirrored, roughness) * surface_part * mirror_open;

  float coat = object.surface.z;
  float3 coat_mirrored = reflect(-to_eye, base_facing);
  float3 coat_part = mirrored_part(float3(0.04), coat_roughness, coat_n_v);
  float3 coat_light = mirrored_surroundings(frame, corner.place, coat_mirrored, coat_roughness) * coat_part * mirror_open;

  float n_l = saturate(dot(facing, frame.sun.xyz));
  // Interleaved gradient noise turns the sample pattern from pixel to pixel.
  float noise = fract(52.9829189 * fract(dot(floor(corner.position.xy), float2(0.06711056, 0.00583715))));
  if (frame.sun.w >= 0.0 && n_l > 0.0 && dot(base_facing, frame.sun.xyz) > 0.0) {
    float3 light = frame.sun_light.rgb * sun_visibility(frame, shadow_map, corner.place, base_facing, noise);
    float halfway_cosine = saturate(dot(to_eye, normalize(to_eye + frame.sun.xyz)));
    float3 shine = is_haze ? float3(0.0)
        : mirrored_share(f0, halfway_cosine) * highlight(facing, to_eye, frame.sun.xyz, roughness);
    color += light * (matte * n_l + shine);
    coat_light += light * mirrored_share(float3(0.04), halfway_cosine)
        * highlight(base_facing, to_eye, frame.sun.xyz, coat_roughness);
  }
  color += picture * object.glow.rgb;
  color = color * (1.0 - coat * coat_part) + coat * coat_light;

  if (is_glass || is_haze) {
    // What the surface mirrors is missing in what comes through, and a highlight covers it.
    float mirrored_most = max(surface_part.r, max(surface_part.g, surface_part.b));
    float3 bright = color * frame.eye.w;
    float brightest = min(max(bright.r, max(bright.g, bright.b)), 1.0);
    float covered = max(opacity + (1.0 - opacity) * mirrored_most, is_glass ? brightest : 0.0);
    // The window mixes colors as they are on the screen, so the light is taken as if it came
    // from a surface that covers everything, and thinned out afterwards.
    float3 seen = on_screen(bright / max(covered, 1e-4)) + (noise - 0.5) / 255.0;
    return float4(seen, 1.0) * covered * picture_texel.a;
  }
  // Less than one step of brightness of noise hides bands in soft gradients.
  return float4(on_screen(color * frame.eye.w) + (noise - 0.5) / 255.0, 1.0);
}

// --- pictures: a sheet's elements into its texture, and a space's picture into the window --- //

constexpr sampler space_picture_sampler(coord::normalized, address::clamp_to_edge, filter::linear, mip_filter::none);

struct SpacePictureCorner {
  float4 position [[position]];
  float2 uv;
};

vertex SpacePictureCorner space_sheet_vertex(uint index [[vertex_id]]) {
  float2 uv = float2((index << 1) & 2, index & 2);
  return {float4(uv * float2(2.0, -2.0) + float2(-1.0, 1.0), 0.0, 1.0), uv};
}

// The picture of a sheet's elements, drawn like a window, as light: the target turns it back into
// sRGB, so that smaller levels are averages of light.
fragment float4 space_sheet_fragment(
    SpacePictureCorner corner [[stage_in]],
    texture2d<float> source [[texture(SpaceTextureIndex_Picture)]]) {
  float4 drawn = source.sample(space_picture_sampler, corner.uv, level(0));
  float3 color = drawn.rgb;
  float3 high = pow(abs((color + 0.055) / 1.055), 2.4);
  return float4(select(high, color / 12.92, color <= 0.04045), drawn.a);
}

vertex SpacePictureCorner space_in_window_vertex(
    uint index [[vertex_id]],
    constant Size_DevicePixels *window_size [[buffer(GlobalInputIndex_ViewportSize)]],
    constant SpacePlacement &placement [[buffer(SpaceInputIndex_Placement)]]) {
  float2 bounds_origin = float2(placement.bounds.origin.x, placement.bounds.origin.y);
  float2 bounds_size = float2(placement.bounds.size.width, placement.bounds.size.height);
  float2 mask_origin = float2(placement.mask.origin.x, placement.mask.origin.y);
  float2 mask_size = float2(placement.mask.size.width, placement.mask.size.height);
  float2 origin = max(bounds_origin, mask_origin);
  float2 end = min(bounds_origin + bounds_size, mask_origin + mask_size);
  float2 pixel = origin + float2(index & 1, index >> 1) * max(end - origin, 0.0);
  // The viewport replaces the depth with that of the draw order.
  return {to_device_position_impl(pixel, window_size), (pixel - bounds_origin) / bounds_size};
}

fragment float4 space_in_window_fragment(
    SpacePictureCorner corner [[stage_in]],
    constant SpacePlacement &placement [[buffer(SpaceInputIndex_Placement)]],
    texture2d<float> source [[texture(SpaceTextureIndex_Picture)]],
    // What can be seen through, where it was drawn apart; else empty.
    texture2d<float> front [[texture(SpaceTextureIndex_Front)]]) {
  float4 over = front.sample(space_picture_sampler, corner.uv, level(0));
  float4 color = over + source.sample(space_picture_sampler, corner.uv, level(0)) * (1.0 - over.a);
  // The window's blending multiplies with the alpha.
  return float4(color.rgb / max(color.a, 1e-4), color.a * placement.opacity);
}

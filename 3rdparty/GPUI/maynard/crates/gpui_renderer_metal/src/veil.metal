// maynard: draws a veil (gpui's scene::veil): the picture beneath it is smeared to the sides, then up and down, and
// tinted, except for the areas it leaves clear. The WGSL and HLSL shaders of the same names do the same.
//
// The build script appends this file to shaders.metal, so both share one library.

// `VeilValues` in gpui. Rectangles are the left, top, right and bottom edge in pixels.
struct Veil {
  float4 covered;
  float4 tint;
  float2 window_size;
  float blur;
  float opacity;
};

// `VeilClearing` in gpui.
struct VeilClearing {
  float4 edges;
  float4 corner_radii;
};

// The pixel of `picture` at `pixel`; beyond the veil's edge the one at the edge.
static float4 veil_pixel(constant Veil &veil, texture2d<float> picture, int2 pixel) {
  int2 first = int2(veil.covered.xy);
  int2 last = max(int2(veil.covered.zw) - 1, first);
  return picture.read(uint2(clamp(pixel, first, last)));
}

// The average around `pixel` along `direction`, weighted by a bell curve.
static float4 veil_smear(constant Veil &veil, texture2d<float> picture, int2 pixel, int2 direction) {
  int reach = int(ceil(veil.blur * 3.0));
  float4 sum = veil_pixel(veil, picture, pixel);
  float weights = 1.0;
  for (int i = 1; i <= reach; i++) {
    float from_center = float(i) / veil.blur;
    float weight = exp(-0.5 * from_center * from_center);
    sum += weight * (veil_pixel(veil, picture, pixel - direction * i) +
                     veil_pixel(veil, picture, pixel + direction * i));
    weights += 2.0 * weight;
  }
  return sum / weights;
}

// The picture beneath the veil as it shows through it. The tint keeps the alpha: what is transparent stays so.
static float4 veiled(constant Veil &veil, texture2d<float> smeared, int2 pixel, float4 sharp) {
  float2 at = float2(pixel);
  if (any(at < veil.covered.xy) || any(at >= veil.covered.zw)) {
    return sharp;
  }
  float4 soft = veil_smear(veil, smeared, pixel, int2(0, 1));
  float4 tinted = float4(mix(soft.rgb, veil.tint.rgb * soft.a, veil.tint.a), soft.a);
  return mix(sharp, tinted, veil.opacity);
}

static float4 veil_position(constant Veil &veil, float2 pixel) {
  return float4(pixel / veil.window_size * float2(2.0, -2.0) + float2(-1.0, 1.0), 0.0, 1.0);
}

struct VeilCorner {
  float4 position [[position]];
};

vertex VeilCorner veil_vertex(
    uint index [[vertex_id]],
    constant Veil &veil [[buffer(VeilInputIndex_Values)]]) {
  return VeilCorner{veil_position(veil, float2(index & 1, index >> 1) * veil.window_size)};
}

fragment float4 veil_smear_fragment(
    VeilCorner corner [[stage_in]],
    constant Veil &veil [[buffer(VeilInputIndex_Values)]],
    texture2d<float> beneath [[texture(VeilTextureIndex_Beneath)]]) {
  return veil_smear(veil, beneath, int2(corner.position.xy), int2(1, 0));
}

fragment float4 veil_fragment(
    VeilCorner corner [[stage_in]],
    constant Veil &veil [[buffer(VeilInputIndex_Values)]],
    texture2d<float> beneath [[texture(VeilTextureIndex_Beneath)]],
    texture2d<float> smeared [[texture(VeilTextureIndex_Smeared)]]) {
  int2 pixel = int2(corner.position.xy);
  return veiled(veil, smeared, pixel, beneath.read(uint2(pixel)));
}

struct VeilClearingCorner {
  float4 position [[position]];
  float4 edges [[flat]];
  float4 corner_radii [[flat]];
};

vertex VeilClearingCorner veil_clearing_vertex(
    uint index [[vertex_id]], uint instance [[instance_id]],
    constant Veil &veil [[buffer(VeilInputIndex_Values)]],
    constant VeilClearing *clearings [[buffer(VeilInputIndex_Clearings)]]) {
  VeilClearing clearing = clearings[instance];
  float2 pixel = mix(clearing.edges.xy, clearing.edges.zw, float2(index & 1, index >> 1));
  return VeilClearingCorner{veil_position(veil, pixel), clearing.edges, clearing.corner_radii};
}

fragment float4 veil_clearing_fragment(
    VeilClearingCorner corner [[stage_in]],
    constant Veil &veil [[buffer(VeilInputIndex_Values)]],
    texture2d<float> beneath [[texture(VeilTextureIndex_Beneath)]],
    texture2d<float> smeared [[texture(VeilTextureIndex_Smeared)]]) {
  float2 half_size = (corner.edges.zw - corner.edges.xy) * 0.5;
  float2 from_center = corner.position.xy - corner.edges.xy - half_size;
  bool left = from_center.x < 0.0;
  float radius = from_center.y < 0.0 ? (left ? corner.corner_radii.x : corner.corner_radii.y)
                                     : (left ? corner.corner_radii.w : corner.corner_radii.z);
  float2 beyond = abs(from_center) - half_size + radius;
  float outside = length(max(beyond, 0.0)) + min(max(beyond.x, beyond.y), 0.0) - radius;
  int2 pixel = int2(corner.position.xy);
  float4 sharp = beneath.read(uint2(pixel));
  return mix(veiled(veil, smeared, pixel, sharp), sharp, saturate(0.5 - outside));
}

// maynard: draws a veil (gpui's scene::veil): the picture beneath it is smeared to the sides, then up and down, and
// tinted, except for the areas it leaves clear. The WGSL and Metal shaders of the same names do the same.

// The window's own shaders use the constant buffers b0 and b1 and the resources t1 to t3, which stay bound.
// `VeilValues` in gpui. Rectangles are the left, top, right and bottom edge in pixels.
cbuffer Veil : register(b2) {
    float4 veil_covered;
    float4 veil_tint;
    float2 veil_window_size;
    float veil_blur;
    float veil_opacity;
};

// `VeilClearing` in gpui.
struct VeilClearing {
    float4 edges;
    float4 corner_radii;
};

// What was drawn beneath the veil.
Texture2D<float4> veil_beneath : register(t0);
// The same smeared to the sides.
Texture2D<float4> veil_smeared : register(t4);
StructuredBuffer<VeilClearing> veil_clearings : register(t5);

// The pixel of `picture` at `pixel`; beyond the veil's edge the one at the edge.
float4 veil_pixel(Texture2D<float4> picture, int2 pixel) {
    int2 first = int2(veil_covered.xy);
    int2 last = max(int2(veil_covered.zw) - 1, first);
    return picture.Load(int3(clamp(pixel, first, last), 0));
}

// The average around `pixel` along `direction`, weighted by a bell curve.
float4 veil_smear(Texture2D<float4> picture, int2 pixel, int2 direction) {
    int reach = int(ceil(veil_blur * 3.0));
    float4 sum = veil_pixel(picture, pixel);
    float weights = 1.0;
    [loop]
    for (int i = 1; i <= reach; i++) {
        float from_center = float(i) / veil_blur;
        float weight = exp(-0.5 * from_center * from_center);
        sum += weight * (veil_pixel(picture, pixel - direction * i) + veil_pixel(picture, pixel + direction * i));
        weights += 2.0 * weight;
    }
    return sum / weights;
}

// The picture beneath the veil as it shows through it. The tint keeps the alpha: what is transparent stays so.
float4 veiled(int2 pixel, float4 sharp) {
    float2 at = float2(pixel);
    if (any(at < veil_covered.xy) || any(at >= veil_covered.zw)) {
        return sharp;
    }
    float4 soft = veil_smear(veil_smeared, pixel, int2(0, 1));
    float4 tinted = float4(lerp(soft.rgb, veil_tint.rgb * soft.a, veil_tint.a), soft.a);
    return lerp(sharp, tinted, veil_opacity);
}

float4 veil_position(float2 pixel) {
    return float4(pixel / veil_window_size * float2(2.0, -2.0) + float2(-1.0, 1.0), 0.0, 1.0);
}

float4 veil_vertex(uint index : SV_VertexID) : SV_Position {
    return veil_position(float2(index & 1, index >> 1) * veil_window_size);
}

float4 veil_smear_fragment(float4 position : SV_Position) : SV_Target {
    return veil_smear(veil_beneath, int2(position.xy), int2(1, 0));
}

float4 veil_fragment(float4 position : SV_Position) : SV_Target {
    int2 pixel = int2(position.xy);
    return veiled(pixel, veil_beneath.Load(int3(pixel, 0)));
}

struct VeilClearingCorner {
    float4 position : SV_Position;
    nointerpolation float4 edges : EDGES;
    nointerpolation float4 corner_radii : RADII;
};

VeilClearingCorner veil_clearing_vertex(uint index : SV_VertexID, uint instance : SV_InstanceID) {
    VeilClearing clearing = veil_clearings[instance];
    VeilClearingCorner corner;
    corner.position = veil_position(lerp(clearing.edges.xy, clearing.edges.zw, float2(index & 1, index >> 1)));
    corner.edges = clearing.edges;
    corner.corner_radii = clearing.corner_radii;
    return corner;
}

float4 veil_clearing_fragment(VeilClearingCorner corner) : SV_Target {
    float2 half_size = (corner.edges.zw - corner.edges.xy) * 0.5;
    float2 from_center = corner.position.xy - corner.edges.xy - half_size;
    bool left = from_center.x < 0.0;
    float radius = from_center.y < 0.0 ? (left ? corner.corner_radii.x : corner.corner_radii.y)
                                       : (left ? corner.corner_radii.w : corner.corner_radii.z);
    float2 beyond = abs(from_center) - half_size + radius;
    float outside = length(max(beyond, 0.0)) + min(max(beyond.x, beyond.y), 0.0) - radius;
    int2 pixel = int2(corner.position.xy);
    float4 sharp = veil_beneath.Load(int3(pixel, 0));
    return lerp(veiled(pixel, sharp), sharp, saturate(0.5 - outside));
}

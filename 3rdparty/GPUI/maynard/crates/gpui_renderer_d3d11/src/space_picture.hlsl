// maynard: copies the pictures of the space renderer: the drawn elements of a sheet into its
// texture, and the finished picture of a space into the window.

Texture2D<float4> source : register(t0);
// What can be seen through, where it was drawn apart; else empty.
Texture2D<float4> front : register(t4);
SamplerState source_sampler : register(s0);

struct Corner {
    float4 position : SV_Position;
    float2 uv : TEXCOORD0;
};

Corner space_sheet_vertex(uint index : SV_VertexID) {
    Corner corner;
    corner.uv = float2((index << 1) & 2, index & 2);
    corner.position = float4(corner.uv * float2(2.0, -2.0) + float2(-1.0, 1.0), 0.0, 1.0);
    return corner;
}

// The picture of a sheet's elements, drawn like a window, as light: the target turns it back into
// sRGB, so that smaller levels are averages of light.
float4 space_sheet_fragment(Corner corner) : SV_Target {
    float4 drawn = source.SampleLevel(source_sampler, corner.uv, 0.0);
    float3 color = drawn.rgb;
    float3 high = pow(abs((color + 0.055) / 1.055), 2.4);
    return float4(color <= 0.04045 ? color / 12.92 : high, drawn.a);
}

// The window's own shaders use the constant buffers b0 and b1, which stay bound.
cbuffer Placement : register(b2) {
    // Origin and size in the window's pixels.
    float4 placement_bounds;
    float4 placement_mask;
    float2 placement_window_size;
    float placement_opacity;
    float placement_unused;
};

Corner space_in_window_vertex(uint index : SV_VertexID) {
    float2 origin = max(placement_bounds.xy, placement_mask.xy);
    float2 end = min(placement_bounds.xy + placement_bounds.zw, placement_mask.xy + placement_mask.zw);
    float2 pixel = origin + float2(index & 1, index >> 1) * max(end - origin, 0.0);
    Corner corner;
    // The viewport replaces the depth with that of the draw order.
    corner.position = float4(pixel / placement_window_size * float2(2.0, -2.0) + float2(-1.0, 1.0), 0.0, 1.0);
    corner.uv = (pixel - placement_bounds.xy) / placement_bounds.zw;
    return corner;
}

float4 space_in_window_fragment(Corner corner) : SV_Target {
    float4 over = front.SampleLevel(source_sampler, corner.uv, 0.0);
    float4 color = over + source.SampleLevel(source_sampler, corner.uv, 0.0) * (1.0 - over.a);
    // The window's blending multiplies with the alpha.
    return float4(color.rgb / max(color.a, 1e-4), color.a * placement_opacity);
}

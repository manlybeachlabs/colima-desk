// SPDX-License-Identifier: AGPL-3.0-only
// RUI-KIT-SQ1 patch: continuous corners for glass panes.
// RUI-GLASS0 patch: the glass pane on DirectX 11, the same steps as `gpui-pre-wgpu/src/glass.wgsl`.
// Blur passes (dual Kawase, down then up) and the composite that draws the blurred backdrop inside
// a rounded rectangle (or the smooth union of two), bent near the rim, tinted, saturated and lit.
// Compiled at run time (D3DCompile) the first time a frame has glass. Positions are target pixels.

cbuffer GlassParams: register(b2) {
    float2 src_size;    // size of the bound texture
    float2 src_valid;   // the part of it that holds this pane's pixels
    float2 target_size;
    float offset;       // blur tap distance, in source texels
    float scale;        // composite: frame pixels per texel of the blurred texture
    float4 rect;        // area drawn: x, y, width, height
    float4 region;      // composite: origin of the copied region in the frame, valid texels
    float4 shape_a;
    float4 shape_b;
    float4 shape;       // radius a, radius b, blend, has b
    float4 tint;
    float4 fallback;
    float4 lens;        // refraction, bevel, saturation, rim
    float4 light;       // x, y, strength, specular
    float4 flags;       // premultiplied alpha, use fallback, opacity, device pixels per point
    float4 shadow;      // strength, corner smoothing, 0, 0
};

Texture2D<float4> t_glass: register(t4);
SamplerState s_glass: register(s1);

float4 glass_vertex(uint vertex_id: SV_VertexID): SV_Position {
    float2 unit = float2(float(vertex_id & 1u), 0.5 * float(vertex_id & 2u));
    float2 p = rect.xy + unit * rect.zw;
    float2 ndc = p / target_size * float2(2.0, -2.0) + float2(-1.0, 1.0);
    return float4(ndc, 0.0, 1.0);
}

float4 glass_tap(float2 p) {
    float2 c = clamp(p, float2(0.5, 0.5), src_valid - float2(0.5, 0.5));
    return t_glass.SampleLevel(s_glass, c / src_size, 0.0);
}

float4 glass_down_fragment(float4 position: SV_Position): SV_Target {
    float2 p = position.xy * 2.0;
    float o = offset;
    float4 sum = glass_tap(p) * 4.0;
    sum += glass_tap(p + float2(-o, -o));
    sum += glass_tap(p + float2(o, -o));
    sum += glass_tap(p + float2(-o, o));
    sum += glass_tap(p + float2(o, o));
    return sum / 8.0;
}

float4 glass_up_fragment(float4 position: SV_Position): SV_Target {
    float2 p = position.xy * 0.5;
    float o = offset;
    float4 sum = glass_tap(p + float2(-2.0 * o, 0.0));
    sum += glass_tap(p + float2(2.0 * o, 0.0));
    sum += glass_tap(p + float2(0.0, -2.0 * o));
    sum += glass_tap(p + float2(0.0, 2.0 * o));
    sum += glass_tap(p + float2(-o, -o)) * 2.0;
    sum += glass_tap(p + float2(o, -o)) * 2.0;
    sum += glass_tap(p + float2(-o, o)) * 2.0;
    sum += glass_tap(p + float2(o, o)) * 2.0;
    return sum / 12.0;
}

// Continuous corners (RUI-KIT-SQ1; the idea and constant from sonorahq/gpui a2ca603, Apache-2.0): see
// `corner_shape` in shaders.hlsl, which the quads use, so a pane and its ring agree.
float glass_round_box(float2 p, float4 b, float r) {
    float2 half_size = b.zw * 0.5;
    float rr = min(r, min(half_size.x, half_size.y));
    float extent = rr;
    float exponent = 2.0;
    float smoothing = shadow.y;
    if (smoothing > 0.0 && rr > 0.0) {
        extent = max(rr, min(rr * (1.0 + 0.528665 * smoothing), min(half_size.x, half_size.y)));
        float inset = (1.0 - sqrt(0.5)) * rr / extent;
        exponent = -1.0 / log2(1.0 - inset);
    }
    float2 q = abs(p - (b.xy + half_size)) - half_size + float2(extent, extent);
    float2 outside = max(q, float2(0.0, 0.0));
    float inside = min(max(q.x, q.y), 0.0);
    if (exponent == 2.0) {
        return length(outside) + inside - extent;
    }
    float norm = pow(pow(outside.x, exponent) + pow(outside.y, exponent), 1.0 / exponent);
    if (norm <= 0.0) {
        return inside - extent;
    }
    float slope = length(pow(outside / norm, float2(exponent - 1.0, exponent - 1.0)));
    return (norm - extent) / slope + inside;
}

// Signed distance to the pane: negative inside. Two shapes melt into one (smooth union).
float glass_distance(float2 p) {
    float d = glass_round_box(p, shape_a, shape.x);
    if (shape.w > 0.5) {
        float d2 = glass_round_box(p, shape_b, shape.y);
        float k = max(shape.z, 0.0001);
        float h = max(k - abs(d - d2), 0.0) / k;
        d = min(d, d2) - h * h * k * 0.25;
    }
    return d;
}

float3 glass_backdrop(float2 p) {
    float2 q = (p - region.xy) / scale;
    float2 c = clamp(q, float2(0.5, 0.5), region.zw - float2(0.5, 0.5));
    return t_glass.SampleLevel(s_glass, c / src_size, 0.0).rgb;
}

float4 glass_composite_fragment(float4 position: SV_Position): SV_Target {
    float2 p = position.xy;
    float d = glass_distance(p);
    float coverage = saturate(0.5 - d);
    float unit = max(flags.w, 0.5);
    float shadow_alpha = 0.0;
    if (shadow.x > 0.0) {
        float ds = max(glass_distance(p - float2(0.0, 2.0 * unit)), 0.0) / unit;
        shadow_alpha = shadow.x * (0.55 * exp(-ds * ds / 8.0) + 0.45 * exp(-ds * ds / 72.0)) * flags.z;
    }
    if (coverage <= 0.0) {
        if (shadow_alpha <= 0.002) {
            discard;
        }
        return float4(0.0, 0.0, 0.0, shadow_alpha);
    }
    float e = 0.75;
    float2 gradient = float2(
        glass_distance(p + float2(e, 0.0)) - glass_distance(p - float2(e, 0.0)),
        glass_distance(p + float2(0.0, e)) - glass_distance(p - float2(0.0, e)));
    float2 n = float2(0.0, -1.0);
    if (length(gradient) > 0.0001) {
        n = normalize(gradient);
    }
    float inside = max(-d, 0.0);
    float t = saturate(inside / max(lens.y, 1.0));
    float bend = (1.0 - t) * (1.0 - t);

    float3 color;
    if (flags.y > 0.5) {
        color = fallback.rgb;
    } else {
        float2 shift = n * lens.x * bend;
        color = float3(
            glass_backdrop(p + shift * 1.08).r,
            glass_backdrop(p + shift).g,
            glass_backdrop(p + shift * 0.92).b);
        float luma = dot(color, float3(0.2126, 0.7152, 0.0722));
        color = saturate(lerp(float3(luma, luma, luma), color, lens.z));
        color = lerp(color, tint.rgb, tint.a);
    }

    float2 light_dir = normalize(float2(-0.45, -1.0));
    float facing = dot(n, light_dir);
    float rim_band = 1.0 - smoothstep(0.0, 1.5 * unit, inside);
    float rim = lens.w * rim_band * (0.25 + 0.75 * abs(facing));
    float sheen = light.w * bend * max(facing, 0.0) * 0.35;
    float glow = 0.0;
    if (light.z > 0.0) {
        float radius = max(min(shape_a.z, shape_a.w) * 0.9, 24.0 * unit);
        float dl = length(p - light.xy) / radius;
        glow = light.z * (exp(-dl * dl) * 0.22 + rim_band * exp(-dl * dl * 0.5) * 0.5);
    }
    float add = saturate(rim + sheen + glow);
    color = color + (float3(1.0, 1.0, 1.0) - color) * add;

    float alpha = coverage * flags.z;
    if (flags.y > 0.5) {
        alpha = alpha * fallback.a;
    }
    float a = alpha + shadow_alpha * (1.0 - alpha);
    float3 c = color * alpha / max(a, 0.0001);
    if (flags.x > 0.5) {
        return float4(c * a, a);
    }
    return float4(c, a);
}

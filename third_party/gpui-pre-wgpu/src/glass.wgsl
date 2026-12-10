// SPDX-License-Identifier: AGPL-3.0-only
// RUI-KIT-SQ1 patch: continuous corners for glass panes (corner_smoothing).
// RUI-GLASS0 patch: the glass pane. Blur passes (dual Kawase, down then up) and the composite
// that draws the blurred backdrop inside a rounded rectangle (or the smooth union of two),
// bent near the rim, tinted, saturated and lit. Positions are target pixels.

struct GlassUniforms {
    src_size: vec2<f32>,    // size of the bound texture
    src_valid: vec2<f32>,   // the part of it that holds this pane's pixels
    target_size: vec2<f32>,
    offset: f32,            // blur tap distance, in source texels
    scale: f32,             // composite: frame pixels per texel of the blurred texture
    rect: vec4<f32>,        // area drawn: x, y, width, height
    region: vec4<f32>,      // composite: origin of the copied region in the frame, valid texels
    shape_a: vec4<f32>,
    shape_b: vec4<f32>,
    shape: vec4<f32>,       // radius a, radius b, blend, has b
    tint: vec4<f32>,
    fallback: vec4<f32>,
    lens: vec4<f32>,        // refraction, bevel, saturation, rim
    light: vec4<f32>,       // x, y, strength, specular
    flags: vec4<f32>,       // premultiplied alpha, use fallback, opacity, device pixels per point
    shadow: vec4<f32>,      // strength, corner smoothing, 0, 0
}

@group(0) @binding(0) var<uniform> u: GlassUniforms;
@group(1) @binding(0) var t_src: texture_2d<f32>;
@group(1) @binding(1) var s_src: sampler;

struct GlassVarying {
    @builtin(position) position: vec4<f32>,
}

@vertex
fn vs_glass(@builtin(vertex_index) vertex_id: u32) -> GlassVarying {
    let unit = vec2<f32>(f32(vertex_id & 1u), 0.5 * f32(vertex_id & 2u));
    let p = u.rect.xy + unit * u.rect.zw;
    let ndc = p / u.target_size * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0);
    var out: GlassVarying;
    out.position = vec4<f32>(ndc, 0.0, 1.0);
    return out;
}

fn glass_tap(p: vec2<f32>) -> vec4<f32> {
    let c = clamp(p, vec2<f32>(0.5), u.src_valid - vec2<f32>(0.5));
    return textureSampleLevel(t_src, s_src, c / u.src_size, 0.0);
}

@fragment
fn fs_glass_down(input: GlassVarying) -> @location(0) vec4<f32> {
    let p = input.position.xy * 2.0;
    let o = u.offset;
    var sum = glass_tap(p) * 4.0;
    sum += glass_tap(p + vec2<f32>(-o, -o));
    sum += glass_tap(p + vec2<f32>(o, -o));
    sum += glass_tap(p + vec2<f32>(-o, o));
    sum += glass_tap(p + vec2<f32>(o, o));
    return sum / 8.0;
}

@fragment
fn fs_glass_up(input: GlassVarying) -> @location(0) vec4<f32> {
    let p = input.position.xy * 0.5;
    let o = u.offset;
    var sum = glass_tap(p + vec2<f32>(-2.0 * o, 0.0));
    sum += glass_tap(p + vec2<f32>(2.0 * o, 0.0));
    sum += glass_tap(p + vec2<f32>(0.0, -2.0 * o));
    sum += glass_tap(p + vec2<f32>(0.0, 2.0 * o));
    sum += glass_tap(p + vec2<f32>(-o, -o)) * 2.0;
    sum += glass_tap(p + vec2<f32>(o, -o)) * 2.0;
    sum += glass_tap(p + vec2<f32>(-o, o)) * 2.0;
    sum += glass_tap(p + vec2<f32>(o, o)) * 2.0;
    return sum / 12.0;
}

// Continuous corners (RUI-KIT-SQ1; the idea and constant from sonorahq/gpui a2ca603, Apache-2.0): a
// corner of radius r smoothed by s starts r * (1 + 0.528665 s) along each edge and follows a
// superellipse whose exponent keeps it crossing the diagonal where the round corner would. The
// shader of the quads (`shaders.wgsl`, `corner_shape`) does the same, so a pane and its ring agree.
fn glass_round_box(p: vec2<f32>, b: vec4<f32>, r: f32) -> f32 {
    let half = b.zw * 0.5;
    let rr = min(r, min(half.x, half.y));
    var extent = rr;
    var exponent = 2.0;
    let smoothing = u.shadow.y;
    if (smoothing > 0.0 && rr > 0.0) {
        extent = max(rr, min(rr * (1.0 + 0.528665 * smoothing), min(half.x, half.y)));
        let inset = (1.0 - sqrt(0.5)) * rr / extent;
        exponent = -1.0 / log2(1.0 - inset);
    }
    let q = abs(p - (b.xy + half)) - half + vec2<f32>(extent);
    let outside = max(q, vec2<f32>(0.0));
    let inside = min(max(q.x, q.y), 0.0);
    if (exponent == 2.0) {
        return length(outside) + inside - extent;
    }
    let norm = pow(pow(outside.x, exponent) + pow(outside.y, exponent), 1.0 / exponent);
    if (norm <= 0.0) {
        return inside - extent;
    }
    let slope = length(pow(outside / norm, vec2<f32>(exponent - 1.0)));
    return (norm - extent) / slope + inside;
}

// Signed distance to the pane: negative inside. Two shapes melt into one (smooth union).
fn glass_distance(p: vec2<f32>) -> f32 {
    var d = glass_round_box(p, u.shape_a, u.shape.x);
    if (u.shape.w > 0.5) {
        let d2 = glass_round_box(p, u.shape_b, u.shape.y);
        let k = max(u.shape.z, 0.0001);
        let h = max(k - abs(d - d2), 0.0) / k;
        d = min(d, d2) - h * h * k * 0.25;
    }
    return d;
}

fn glass_backdrop(p: vec2<f32>) -> vec3<f32> {
    let q = (p - u.region.xy) / u.scale;
    let c = clamp(q, vec2<f32>(0.5), u.region.zw - vec2<f32>(0.5));
    return textureSampleLevel(t_src, s_src, c / u.src_size, 0.0).rgb;
}

@fragment
fn fs_glass_composite(input: GlassVarying) -> @location(0) vec4<f32> {
    let p = input.position.xy;
    let d = glass_distance(p);
    let coverage = clamp(0.5 - d, 0.0, 1.0);
    let unit = max(u.flags.w, 0.5);
    // The soft shadow around the pane: two falloffs (a tight contact one and a wide one), a little lower than the pane.
    var shadow_alpha = 0.0;
    if (u.shadow.x > 0.0) {
        let ds = max(glass_distance(p - vec2<f32>(0.0, 2.0 * unit)), 0.0) / unit;
        shadow_alpha = u.shadow.x * (0.55 * exp(-ds * ds / 8.0) + 0.45 * exp(-ds * ds / 72.0)) * u.flags.z;
    }
    if (coverage <= 0.0) {
        if (shadow_alpha <= 0.002) {
            discard;
        }
        if (u.flags.x > 0.5) {
            return vec4<f32>(0.0, 0.0, 0.0, shadow_alpha);
        }
        return vec4<f32>(0.0, 0.0, 0.0, shadow_alpha);
    }
    let e = 0.75;
    let gradient = vec2<f32>(
        glass_distance(p + vec2<f32>(e, 0.0)) - glass_distance(p - vec2<f32>(e, 0.0)),
        glass_distance(p + vec2<f32>(0.0, e)) - glass_distance(p - vec2<f32>(0.0, e)),
    );
    var n = vec2<f32>(0.0, -1.0);
    if (length(gradient) > 0.0001) {
        n = normalize(gradient);
    }
    let inside = max(-d, 0.0);
    let t = clamp(inside / max(u.lens.y, 1.0), 0.0, 1.0);
    // Strongest at the rim, gone past the bevel: a convex edge.
    let bend = (1.0 - t) * (1.0 - t);

    var color: vec3<f32>;
    if (u.flags.y > 0.5) {
        color = u.fallback.rgb;
    } else {
        // The rim shows what lies just beyond it, squeezed in; a hint of dispersion.
        let shift = n * u.lens.x * bend;
        color = vec3<f32>(
            glass_backdrop(p + shift * 1.08).r,
            glass_backdrop(p + shift).g,
            glass_backdrop(p + shift * 0.92).b,
        );
        let luma = dot(color, vec3<f32>(0.2126, 0.7152, 0.0722));
        color = clamp(mix(vec3<f32>(luma), color, u.lens.z), vec3<f32>(0.0), vec3<f32>(1.0));
        color = mix(color, u.tint.rgb, u.tint.a);
    }

    let light_dir = normalize(vec2<f32>(-0.45, -1.0));
    let facing = dot(n, light_dir);
    let rim_band = 1.0 - smoothstep(0.0, 1.5 * unit, inside);
    let rim = u.lens.w * rim_band * (0.25 + 0.75 * abs(facing));
    let sheen = u.light.w * bend * max(facing, 0.0) * 0.35;
    var glow = 0.0;
    if (u.light.z > 0.0) {
        let radius = max(min(u.shape_a.z, u.shape_a.w) * 0.9, 24.0 * unit);
        let dl = length(p - u.light.xy) / radius;
        glow = u.light.z * (exp(-dl * dl) * 0.22 + rim_band * exp(-dl * dl * 0.5) * 0.5);
    }
    let add = clamp(rim + sheen + glow, 0.0, 1.0);
    color = color + (vec3<f32>(1.0) - color) * add;

    var alpha = coverage * u.flags.z;
    if (u.flags.y > 0.5) {
        alpha = alpha * u.fallback.a;
    }
    // At the anti-aliased edge the shadow fills what the pane leaves.
    let a = alpha + shadow_alpha * (1.0 - alpha);
    let c = color * alpha / max(a, 0.0001);
    if (u.flags.x > 0.5) {
        return vec4<f32>(c * a, a);
    }
    return vec4<f32>(c, a);
}

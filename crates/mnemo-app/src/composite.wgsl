// Final pass: studio background, depth-aware blurred ambient occlusion, filmic tone mapping of
// the HDR scene, and selection outlines.

struct Params {
    texel: vec4<f32>, // xy = 1 / size, z = 1 if the target is sRGB, w = AO radius
    proj: vec4<f32>,
};

@group(0) @binding(0) var hdr: texture_2d<f32>;
@group(0) @binding(1) var mask: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;
@group(0) @binding(3) var<uniform> u: Params;
@group(0) @binding(4) var ao_tex: texture_2d<f32>;
@group(0) @binding(5) var nd_tex: texture_2d<f32>;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs(@builtin(vertex_index) i: u32) -> VOut {
    let xy = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var o: VOut;
    o.pos = vec4<f32>(xy * 2.0 - 1.0, 0.0, 1.0);
    o.uv = vec2<f32>(xy.x, 1.0 - xy.y);
    return o;
}

/// A per-pixel hash in [0, 1): the paper grain behind the model.
fn grain(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(0.1031, 0.1030));
    let r = q + dot(q, q.yx + 33.33);
    return fract((r.x + r.y) * r.x);
}

fn aces(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

// 5x5 blur that only averages pixels at a similar depth, so AO does not bleed across edges.
fn blurred_ao(uv: vec2<f32>) -> f32 {
    let size = vec2<i32>(textureDimensions(ao_tex));
    let px = clamp(vec2<i32>(uv * vec2<f32>(size)), vec2<i32>(0), size - 1);
    let d0 = textureLoad(nd_tex, px, 0).w;
    if (d0 <= 0.0) {
        return 1.0;
    }
    var sum = 0.0;
    var wsum = 0.0;
    for (var y = -2; y <= 2; y++) {
        for (var x = -2; x <= 2; x++) {
            let q = clamp(px + vec2<i32>(x, y), vec2<i32>(0), size - 1);
            let d = textureLoad(nd_tex, q, 0).w;
            let w = select(0.0, exp(-abs(d - d0) / max(u.texel.w * 0.3, 1e-4)), d > 0.0);
            sum += textureLoad(ao_tex, q, 0).r * w;
            wsum += w;
        }
    }
    return select(1.0, sum / wsum, wsum > 1e-4);
}

@fragment
fn fs(i: VOut) -> @location(0) vec4<f32> {
    let scene = textureSampleLevel(hdr, samp, i.uv, 0.0);

    // Background: a paper sweep matching the app's paper-and-ink theme (linear values; sRGB
    // #fbf8f4 at the top to #ece5d8 at the bottom), a faint vignette and a fine paper grain.
    let top = vec3<f32>(0.965, 0.939, 0.905);
    let bottom = vec3<f32>(0.839, 0.784, 0.687);
    var bg = mix(top, bottom, smoothstep(0.0, 1.0, i.uv.y));
    let vig = 1.0 - 0.1 * pow(length((i.uv - 0.5) * vec2<f32>(1.2, 1.0)), 2.0);
    bg *= vig;
    let px = floor(i.uv / u.texel.xy);
    bg *= 1.0 + (grain(px) - 0.5) * 0.035;

    let a = scene.a;
    let ao = blurred_ao(i.uv);
    let lit = aces(scene.rgb / max(a, 1e-4) * 0.9 * ao);
    var c = mix(bg, lit, a);

    // Outline: draw where a neighbour is selected/hovered but this pixel is not.
    let m0 = textureSampleLevel(mask, samp, i.uv, 0.0).r;
    var mmax = 0.0;
    for (var k = 0; k < 12; k++) {
        let ang = f32(k) * 0.5235988;
        let off = vec2<f32>(cos(ang), sin(ang)) * u.texel.xy * 3.0;
        mmax = max(mmax, textureSampleLevel(mask, samp, i.uv + off, 0.0).r);
    }
    let edge = clamp((mmax - m0) * 3.0, 0.0, 1.0);
    // Selected: black ink; hovered: deep olive (the theme's link colour). Linear values.
    let outline = select(vec3<f32>(0.102, 0.107, 0.001), vec3<f32>(0.0033), mmax > 0.75);
    c = mix(c, outline, edge);

    if (u.texel.z < 0.5) {
        c = pow(c, vec3<f32>(1.0 / 2.2)); // non-sRGB target: encode manually
    }
    return vec4<f32>(c, 1.0);
}

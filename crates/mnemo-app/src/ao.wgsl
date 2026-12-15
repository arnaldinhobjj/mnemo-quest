// Screen-space ambient occlusion from the view-space normal + depth buffer.
// For each pixel, sample points in the hemisphere above the surface and count how many are
// hidden behind nearby geometry. Creases, joints and contact points come out darker.

struct Params {
    texel: vec4<f32>, // xy = 1 / size, z = sRGB flag, w = AO radius (view units)
    proj: vec4<f32>,  // x = proj[0][0], y = proj[1][1], z = strength
};

@group(0) @binding(0) var nd_tex: texture_2d<f32>;
@group(0) @binding(1) var<uniform> u: Params;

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

fn view_pos(uv: vec2<f32>, depth: f32) -> vec3<f32> {
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    return vec3<f32>(ndc.x * depth / u.proj.x, ndc.y * depth / u.proj.y, -depth);
}

fn hash2(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(12.9898, 78.233))) * 43758.5453);
}

const SAMPLES: i32 = 16;

@fragment
fn fs(i: VOut) -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(nd_tex));
    let px = clamp(vec2<i32>(i.uv * vec2<f32>(size)), vec2<i32>(0), size - 1);
    let nd = textureLoad(nd_tex, px, 0);
    if (nd.w <= 0.0) {
        return vec4<f32>(1.0);
    }
    let n = normalize(nd.xyz);
    let p = view_pos(i.uv, nd.w);
    let radius = u.texel.w;

    // Random rotation per pixel (removed by the blur in the composite pass).
    let ang = hash2(vec2<f32>(px)) * 6.2831853;
    let rnd = vec3<f32>(cos(ang), sin(ang), 0.0);
    let t = normalize(rnd - n * dot(rnd, n));
    let b = cross(n, t);

    var occ = 0.0;
    for (var k = 0; k < SAMPLES; k++) {
        let fk = f32(k);
        // Spiral points over the hemisphere, denser near the centre of the kernel.
        let a = fk * 2.39996;
        let h = (fk + 0.5) / f32(SAMPLES);
        let r_xy = sqrt(1.0 - h * h);
        var dir = t * cos(a) * r_xy + b * sin(a) * r_xy + n * h;
        let scale = mix(0.15, 1.0, (fk / f32(SAMPLES)) * (fk / f32(SAMPLES)));
        let s = p + dir * radius * scale;
        if (s.z >= -1e-3) {
            continue;
        }
        let sd = -s.z;
        let suv = vec2<f32>(s.x * u.proj.x / sd * 0.5 + 0.5, 0.5 - s.y * u.proj.y / sd * 0.5);
        if (any(suv < vec2<f32>(0.0)) || any(suv > vec2<f32>(1.0))) {
            continue;
        }
        let spx = clamp(vec2<i32>(suv * vec2<f32>(size)), vec2<i32>(0), size - 1);
        let scene_d = textureLoad(nd_tex, spx, 0).w;
        if (scene_d <= 0.0) {
            continue;
        }
        let range = smoothstep(0.0, 1.0, radius / max(abs(nd.w - scene_d), 1e-4));
        if (scene_d < sd - radius * 0.03) {
            occ += range;
        }
    }
    let ao = clamp(1.0 - occ / f32(SAMPLES) * u.proj.z * 1.6, 0.0, 1.0);
    return vec4<f32>(ao, 0.0, 0.0, 1.0);
}

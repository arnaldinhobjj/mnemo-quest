// Scene shading: physically based (GGX) metal/paint materials, a shadowed key light,
// fill and rim lights, a procedural studio environment for reflections, procedural surface
// finishes (cast grain, brushed streaks, wrinkle paint, moulded plastic) and a ground plane.
// Outputs: linear HDR colour, a selection mask, and view-space normal + depth for the AO pass.

const PI: f32 = 3.14159265;

struct Globals {
    view_proj: mat4x4<f32>,
    view: mat4x4<f32>,
    light_vp: mat4x4<f32>,
    eye: vec4<f32>,
    key_dir: vec4<f32>,   // xyz = direction towards the key light
    ground: vec4<f32>,    // xyz = centre of the ground disc, w = radius
    cut: vec4<f32>,       // cutaway plane: xyz = normal (zero = off), w = offset
};

struct Part {
    model: mat4x4<f32>,
    n0: vec4<f32>,
    n1: vec4<f32>,
    n2: vec4<f32>,
    color: vec4<f32>,
    params: vec4<f32>, // x: 0 normal / 1 hovered / 2 selected / 3 ground, y: dim, z: metallic, w: roughness
    extra: vec4<f32>,  // x: finish (0 smooth, 1 cast, 2 brushed, 3 wrinkle, 4 moulded), y: detail scale, z: cutaway, w: emissive
};

@group(0) @binding(0) var<uniform> g: Globals;
// The shadow map shares group 0 with the globals: iced's device allows only two bind groups.
@group(0) @binding(1) var shadow_map: texture_depth_2d;
@group(0) @binding(2) var shadow_sampler: sampler_comparison;
@group(1) @binding(0) var<uniform> p: Part;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) local: vec3<f32>,
};

@vertex
fn vs_main(@location(0) pos: vec3<f32>, @location(1) normal: vec3<f32>, @location(2) color: vec4<f32>) -> VOut {
    var o: VOut;
    let w = p.model * vec4<f32>(pos, 1.0);
    o.pos = g.view_proj * w;
    o.world = w.xyz;
    o.normal = p.n0.xyz * normal.x + p.n1.xyz * normal.y + p.n2.xyz * normal.z;
    o.color = color;
    o.local = pos;
    return o;
}

struct ShadowOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) world: vec3<f32>,
};

@vertex
fn vs_shadow(@location(0) pos: vec3<f32>) -> ShadowOut {
    var o: ShadowOut;
    let w = p.model * vec4<f32>(pos, 1.0);
    o.pos = g.light_vp * w;
    o.world = w.xyz;
    return o;
}

// True where the cutaway plane removes this part's material.
fn cut_away(world: vec3<f32>) -> bool {
    return p.extra.z > 0.5 && dot(g.cut.xyz, g.cut.xyz) > 0.5 && dot(world, g.cut.xyz) > g.cut.w;
}

@fragment
fn fs_shadow(i: ShadowOut) {
    if (cut_away(i.world)) {
        discard;
    }
}

// ---- noise -------------------------------------------------------------------------------

fn hash3(p: vec3<f32>) -> f32 {
    var q = fract(p * 0.1031);
    q += dot(q, q.zyx + 31.32);
    return fract((q.x + q.y) * q.z);
}

fn vnoise(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = mix(mix(hash3(i), hash3(i + vec3<f32>(1.0, 0.0, 0.0)), u.x),
                mix(hash3(i + vec3<f32>(0.0, 1.0, 0.0)), hash3(i + vec3<f32>(1.0, 1.0, 0.0)), u.x), u.y);
    let b = mix(mix(hash3(i + vec3<f32>(0.0, 0.0, 1.0)), hash3(i + vec3<f32>(1.0, 0.0, 1.0)), u.x),
                mix(hash3(i + vec3<f32>(0.0, 1.0, 1.0)), hash3(i + vec3<f32>(1.0, 1.0, 1.0)), u.x), u.y);
    return mix(a, b, u.z);
}

fn fbm(p: vec3<f32>) -> f32 {
    return vnoise(p) * 0.55 + vnoise(p * 2.07 + 17.1) * 0.3 + vnoise(p * 4.13 + 41.7) * 0.15;
}

struct Surface {
    n: vec3<f32>,
    albedo_mul: f32,
    rough_add: f32,
};

// Height field for each finish, in the part's local space (stable while parts move).
fn finish_height(kind: f32, q: vec3<f32>) -> f32 {
    if (kind < 1.5) {
        return fbm(q * 2.6);                                   // cast: fine sand grain
    } else if (kind < 2.5) {
        return vnoise(q * vec3<f32>(0.25, 14.0, 14.0)) * 0.7   // brushed: streaks along X
             + vnoise(q * vec3<f32>(0.5, 40.0, 40.0)) * 0.3;
    } else if (kind < 3.5) {
        let w = fbm(q * 3.2);                                   // wrinkle paint: ridged
        return 1.0 - abs(w * 2.0 - 1.0);
    }
    return fbm(q * 5.0);                                        // moulded: soft
}

fn finish_surface(kind: f32, local: vec3<f32>, n: vec3<f32>) -> Surface {
    var s: Surface;
    s.n = n;
    s.albedo_mul = 1.0;
    s.rough_add = 0.0;
    if (kind < 0.5) {
        return s;
    }
    var amp = 0.0;
    var e = 0.0;
    if (kind < 1.5) { amp = 0.4; e = 0.05; s.rough_add = 0.06; }
    else if (kind < 2.5) { amp = 0.22; e = 0.02; s.rough_add = 0.04; }
    else if (kind < 3.5) { amp = 0.9; e = 0.035; s.rough_add = 0.12; }
    else { amp = 0.25; e = 0.03; s.rough_add = 0.05; }
    let h0 = finish_height(kind, local);
    let gx = (finish_height(kind, local + vec3<f32>(e, 0.0, 0.0)) - h0) / e;
    let gy = (finish_height(kind, local + vec3<f32>(0.0, e, 0.0)) - h0) / e;
    let gz = (finish_height(kind, local + vec3<f32>(0.0, 0.0, e)) - h0) / e;
    // Local gradient to world with the normal matrix, then project onto the surface plane.
    let gw = p.n0.xyz * gx + p.n1.xyz * gy + p.n2.xyz * gz;
    let gt = gw - n * dot(gw, n);
    s.n = normalize(n - gt * amp * 0.02);
    s.albedo_mul = 0.93 + 0.14 * h0;
    s.rough_add += (h0 - 0.5) * 0.08;
    return s;
}

// ---- lighting ----------------------------------------------------------------------------

fn shadow_factor(world: vec3<f32>, n: vec3<f32>) -> f32 {
    // Offset along the normal to avoid acne on surfaces facing the light at grazing angles.
    let offset = world + n * (g.ground.w * 0.004);
    let clip = g.light_vp * vec4<f32>(offset, 1.0);
    let ndc = clip.xyz / clip.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, -ndc.y * 0.5 + 0.5);
    if (uv.x <= 0.0 || uv.x >= 1.0 || uv.y <= 0.0 || uv.y >= 1.0 || ndc.z >= 1.0) {
        return 1.0;
    }
    let texel = 1.0 / vec2<f32>(textureDimensions(shadow_map));
    var sum = 0.0;
    for (var y = -2; y <= 2; y++) {
        for (var x = -2; x <= 2; x++) {
            sum += textureSampleCompareLevel(shadow_map, shadow_sampler, uv + vec2<f32>(f32(x), f32(y)) * texel * 1.2, ndc.z - 0.0015);
        }
    }
    return sum / 25.0;
}

fn d_ggx(nh: f32, a: f32) -> f32 {
    let a2 = a * a;
    let d = nh * nh * (a2 - 1.0) + 1.0;
    return a2 / (PI * d * d + 1e-6);
}

fn g_smith(nv: f32, nl: f32, rough: f32) -> f32 {
    let k = (rough + 1.0) * (rough + 1.0) / 8.0;
    return (nv / (nv * (1.0 - k) + k)) * (nl / (nl * (1.0 - k) + k));
}

fn fresnel(f0: vec3<f32>, cos_t: f32) -> vec3<f32> {
    return f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - cos_t, 5.0);
}

// Karis' analytic approximation of the split-sum environment BRDF.
fn env_brdf(f0: vec3<f32>, rough: f32, nv: f32) -> vec3<f32> {
    let c0 = vec4<f32>(-1.0, -0.0275, -0.572, 0.022);
    let c1 = vec4<f32>(1.0, 0.0425, 1.04, -0.04);
    let r = rough * c0 + c1;
    let a004 = min(r.x * r.x, exp2(-9.28 * nv)) * r.x + r.y;
    let ab = vec2<f32>(-1.04, 1.04) * a004 + r.zw;
    return f0 * ab.x + ab.y;
}

// Procedural photo-studio environment: dark floor, soft horizon, bright overhead softboxes.
fn environment(dir: vec3<f32>, rough: f32) -> vec3<f32> {
    let floor_c = vec3<f32>(0.09, 0.09, 0.1);
    let horizon = vec3<f32>(0.5, 0.52, 0.56);
    let sky = vec3<f32>(0.8, 0.83, 0.9);
    let blur = mix(0.05, 0.6, rough);
    var c = mix(floor_c, horizon, smoothstep(-0.25 - blur, 0.02 + blur, dir.y));
    c = mix(c, sky, smoothstep(0.1 - blur, 0.8, dir.y));
    // Softboxes: one overhead, one at the key light, a thin strip at the back.
    let sharp = mix(1.0, 0.18, rough);
    let top = pow(max(dir.y, 0.0), mix(60.0, 3.0, rough)) * 3.0 * sharp;
    let key = pow(max(dot(dir, normalize(g.key_dir.xyz)), 0.0), mix(300.0, 6.0, rough)) * 6.0 * sharp;
    let strip_dir = normalize(vec3<f32>(-0.7, 0.25, -0.65));
    let strip = pow(max(dot(dir, strip_dir), 0.0), mix(120.0, 5.0, rough)) * 2.0 * sharp;
    return c + vec3<f32>(1.0, 0.97, 0.92) * (top + key) + vec3<f32>(0.75, 0.85, 1.0) * strip;
}

fn direct_light(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, base: vec3<f32>, f0: vec3<f32>,
                metal: f32, rough: f32, radiance: vec3<f32>) -> vec3<f32> {
    let h = normalize(l + v);
    let nl = max(dot(n, l), 0.0);
    let nv = max(dot(n, v), 1e-4);
    let nh = max(dot(n, h), 0.0);
    let a = max(rough * rough, 0.002);
    let f = fresnel(f0, max(dot(h, v), 0.0));
    let spec = d_ggx(nh, a) * g_smith(nv, nl, rough) * f / (4.0 * nv * nl + 1e-4);
    let kd = (vec3<f32>(1.0) - f) * (1.0 - metal);
    return (kd * base / PI + spec) * radiance * nl;
}

struct FOut {
    @location(0) color: vec4<f32>,
    @location(1) mask: vec4<f32>,
    @location(2) nd: vec4<f32>,
};

fn view_nd(world: vec3<f32>, n: vec3<f32>) -> vec4<f32> {
    let vn = normalize((g.view * vec4<f32>(n, 0.0)).xyz);
    let vz = -(g.view * vec4<f32>(world, 1.0)).z;
    return vec4<f32>(vn, vz);
}

@fragment
fn fs_main(i: VOut, @builtin(front_facing) front: bool) -> FOut {
    var o: FOut;
    let v = normalize(g.eye.xyz - i.world);

    if (p.params.x > 2.5) {
        // Ground: a paper floor that catches shadows, with an ink grid like graph paper,
        // fading out. Its HDR value is chosen so that after tone mapping it meets the paper
        // background (composite.wgsl).
        let d = length(i.world.xz - g.ground.xz) / g.ground.w;
        let fade = 1.0 - smoothstep(0.35, 1.0, d);
        let sh = shadow_factor(i.world, vec3<f32>(0.0, 1.0, 0.0));
        let cell = g.ground.w * 0.08;
        let gp = abs(fract(i.world.xz / cell - 0.5) - 0.5) / fwidth(i.world.xz / cell);
        let line = 1.0 - min(min(gp.x, gp.y), 1.0);
        let base = vec3<f32>(1.62, 1.24, 0.87) * (0.5 + 0.5 * sh) - vec3<f32>(0.2, 0.17, 0.12) * line;
        let a = fade * 0.92;
        o.color = vec4<f32>(base * a, a);
        o.mask = vec4<f32>(0.0);
        o.nd = view_nd(i.world, vec3<f32>(0.0, 1.0, 0.0));
        return o;
    }

    if (cut_away(i.world)) {
        discard;
    }
    // Looking into a sliced part we see the inside of its walls (back faces): paint them
    // as a flat section face lying in the cut plane, like a technical cutaway drawing.
    let section = p.extra.z > 0.5 && dot(g.cut.xyz, g.cut.xyz) > 0.5 && !front;

    var n = normalize(i.normal);
    if (dot(n, v) < 0.0) {
        n = -n; // two-sided
    }
    var surf = finish_surface(p.extra.x, i.local, n);
    if (section) {
        surf.n = normalize(g.cut.xyz);
        surf.albedo_mul = 1.0;
        surf.rough_add = 0.0;
    }
    n = surf.n;
    var base = p.color.rgb;
    if (i.color.a > 0.5) {
        base = i.color.rgb;
    }
    var metal = p.params.z;
    var rough_in = p.params.w;
    if (section) {
        // Section faces: a warm red, matte, with fine 45° hatching.
        let q = dot(i.world, vec3<f32>(0.7071, 0.7071, 0.0)) + dot(i.world, vec3<f32>(0.0, 0.0, 0.7071));
        let hatch = smoothstep(0.42, 0.5, abs(fract(q * 1.2) - 0.5));
        base = mix(vec3<f32>(0.86, 0.33, 0.24), vec3<f32>(0.66, 0.2, 0.15), hatch);
        metal = 0.0;
        rough_in = 0.7;
    }
    base = pow(base, vec3<f32>(2.2)) * surf.albedo_mul; // authored colours are sRGB
    let rough = clamp(rough_in + surf.rough_add, 0.04, 1.0);
    let f0 = mix(vec3<f32>(0.04), base, metal);
    let nv = max(dot(n, v), 1e-4);

    let key_l = normalize(g.key_dir.xyz);
    let fill_l = normalize(vec3<f32>(-0.65, 0.35, -0.55));
    let rim_l = normalize(vec3<f32>(0.2, 0.5, -1.0));
    let sh = shadow_factor(i.world, n);

    var c = direct_light(n, v, key_l, base, f0, metal, rough, vec3<f32>(3.2, 3.05, 2.85) * sh);
    c += direct_light(n, v, fill_l, base, f0, metal, rough, vec3<f32>(0.55, 0.62, 0.75));
    c += direct_light(n, v, rim_l, base, f0, metal, rough, vec3<f32>(0.9, 0.9, 1.0));

    // Image-based ambient from the procedural environment.
    let hemi = mix(vec3<f32>(0.06, 0.06, 0.065), vec3<f32>(0.32, 0.34, 0.38), n.y * 0.5 + 0.5);
    let occlusion = mix(0.55, 1.0, sh);
    c += base * (1.0 - metal) * hemi * occlusion;
    let r = reflect(-v, n);
    c += environment(r, rough) * env_brdf(f0, rough, nv) * mix(0.6, 1.0, sh);

    // Selected: a highlighter wash of the theme's acid yellow; hovered: a little warmer.
    if (p.params.x > 1.5) {
        // Blend toward the yellow (linear #f9fc50), keeping the part's light and shade.
        let shade = clamp(dot(c, vec3<f32>(0.3, 0.6, 0.1)) * 2.5, 0.25, 1.0);
        c = mix(c, vec3<f32>(0.947, 0.973, 0.08) * (0.35 + 0.65 * shade), 0.55);
    } else if (p.params.x > 0.5) {
        c = c * 1.06 + vec3<f32>(0.014, 0.014, 0.0);
    }
    // Combustion glow: hot gas is self-lit, white-yellow at the core fading to orange.
    let e = p.extra.w;
    if (e > 0.0) {
        let hot = mix(vec3<f32>(3.2, 0.75, 0.08), vec3<f32>(5.0, 2.4, 0.45), e * e);
        c = mix(c, hot * (0.35 + 0.65 * e), min(e * 1.6, 1.0));
    }
    // Fade other parts back when something is selected.
    c = mix(c, c * 0.25 + vec3<f32>(0.01, 0.012, 0.016), p.params.y);

    o.color = vec4<f32>(c, 1.0);
    o.mask = vec4<f32>(select(0.0, select(0.5, 1.0, p.params.x > 1.5), p.params.x > 0.5), 0.0, 0.0, 1.0);
    o.nd = view_nd(i.world, n);
    return o;
}

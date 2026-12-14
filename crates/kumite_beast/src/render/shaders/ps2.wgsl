// The PS2 game's models (engine addition, `render/ps2.rs`): skinned through one joint palette, textured (bilinear or
// nearest, as the material says), vertex colours, a directional light over an ambient term for the lit materials;
// masked (alpha < 0.5 discarded), blended and added variants. Colours stay in gamma space (a non-sRGB surface, as the
// rest of the renderer: textures are sampled as sRGB, lit in linear light and encoded back in the shader).

const MAX_JOINTS: u32 = 192u;

struct Inst {
    view_proj: mat4x4<f32>,
    model: mat4x4<f32>,
    // xyz: the light's direction (towards the light, world space)
    light: vec4<f32>,
    // x: ambient, y: diffuse, z: brightness (the whole model, e.g. a fade), w: 1 = encode sRGB here (a non-sRGB
    // surface)
    params: vec4<f32>,
    // the BR3 game's vertex lighting (`render/ps2.rs` Ps2Light::game): 0..2 towards the lights, 3..5 their colours,
    // 6 the ambient, 7 x: on, y: the scale, z: the clamp
    game: array<vec4<f32>, 8>,
    joints: array<mat4x4<f32>, 192>,
};
@group(0) @binding(0) var<uniform> inst: Inst;
@group(1) @binding(0) var tex: texture_2d<f32>;
@group(1) @binding(1) var smp: sampler;

struct VIn {
    @location(0) pos: vec3<f32>,
    @location(1) nrm: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) col: vec4<f32>,
    @location(4) j: vec4<u32>,
    @location(5) w: vec4<f32>,
};
struct VOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) col: vec4<f32>,
    @location(2) n: vec3<f32>,
};

fn joint(i: u32) -> mat4x4<f32> {
    return inst.joints[min(i, MAX_JOINTS - 1u)];
}

@vertex
fn vs(v: VIn) -> VOut {
    let skin = joint(v.j.x) * v.w.x + joint(v.j.y) * v.w.y + joint(v.j.z) * v.w.z + joint(v.j.w) * v.w.w;
    let m = inst.model * skin;
    var out: VOut;
    out.clip = inst.view_proj * (m * vec4<f32>(v.pos, 1.0));
    out.uv = v.uv;
    out.col = v.col;
    out.n = (m * vec4<f32>(v.nrm, 0.0)).xyz;
    if (inst.game[7].x > 0.5 && dot(v.nrm, v.nrm) > 1e-12) {
        // the VU1 code's: the normal turned by the joint (not renormalised), min(colour x lights, 255) (z: 255 in
        // the colour's units)
        let n = out.n;
        var c = inst.game[6].xyz;
        for (var k = 0; k < 3; k++) {
            c += max(dot(inst.game[k].xyz, n), 0.0) * inst.game[3 + k].xyz;
        }
        out.col = vec4<f32>(min(out.col.rgb * c * inst.game[7].y, vec3<f32>(inst.game[7].z)), out.col.a);
    }
    return out;
}

fn encode(c: vec3<f32>) -> vec3<f32> {
    if (inst.params.w < 0.5) {
        return c;
    }
    let x = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    return select(1.055 * pow(x, vec3<f32>(1.0 / 2.4)) - 0.055, x * 12.92, x <= vec3<f32>(0.0031308));
}

fn to_gamma(c: vec3<f32>) -> vec3<f32> {
    let x = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    return select(1.055 * pow(x, vec3<f32>(1.0 / 2.4)) - 0.055, x * 12.92, x <= vec3<f32>(0.0031308));
}

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    let x = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    return select(pow((x + 0.055) / 1.055, vec3<f32>(2.4)), x / 12.92, x <= vec3<f32>(0.04045));
}

// the GS's modulation: the texel (sampled as sRGB, so taken back to its stored values) times the vertex colour in the
// stored values' space, clamped as the GS clamps (1.0 = 255), then as the surface takes it
fn gs_texel(in: VOut) -> vec4<f32> {
    let t = textureSample(tex, smp, in.uv);
    let g = min(to_gamma(t.rgb) * in.col.rgb * inst.params.z, vec3<f32>(1.0));
    let c = select(to_linear(g), g, inst.params.w > 0.5);
    return vec4<f32>(c, t.a * in.col.a);
}

fn texel(in: VOut) -> vec4<f32> {
    return textureSample(tex, smp, in.uv) * in.col;
}

fn shade(c: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    let l = length(n);
    let d = select(0.0, max(dot(n / max(l, 1e-6), inst.light.xyz), 0.0), l > 1e-6);
    return c * (inst.params.x + inst.params.y * d);
}

@fragment
fn fs(in: VOut) -> @location(0) vec4<f32> {
    return gs_texel(in);
}

@fragment
fn fs_mask(in: VOut) -> @location(0) vec4<f32> {
    let t = gs_texel(in);
    if (t.a < 0.5) {
        discard;
    }
    return vec4<f32>(t.rgb, 1.0);
}

@fragment
fn fs_lit(in: VOut) -> @location(0) vec4<f32> {
    let t = texel(in);
    return vec4<f32>(encode(shade(t.rgb, in.n) * inst.params.z), t.a);
}

@fragment
fn fs_lit_mask(in: VOut) -> @location(0) vec4<f32> {
    let t = texel(in);
    if (t.a < 0.5) {
        discard;
    }
    return vec4<f32>(encode(shade(t.rgb, in.n) * inst.params.z), 1.0);
}

// the 2D layer: rectangles in clip space with a colour (text, panels), the colour as the surface takes it
struct FIn {
    @location(0) pos: vec2<f32>,
    @location(1) col: vec4<f32>,
};
struct FOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) col: vec4<f32>,
};

@vertex
fn vs_flat(v: FIn) -> FOut {
    var out: FOut;
    out.clip = vec4<f32>(v.pos, 0.0, 1.0);
    out.col = v.col;
    return out;
}

@fragment
fn fs_flat(in: FOut) -> @location(0) vec4<f32> {
    return in.col;
}

// the 2D quads (the PS2 game's sprites, `render/ps2.rs` `Quad2`): texel × colour in gamma space as the GS modulates
// (the colour already divided by 0x80), the result as the surface takes it (linearised for an sRGB surface)
struct QIn {
    @location(0) pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) col: vec4<f32>,
};
struct QOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) col: vec4<f32>,
};

@vertex
fn vs_quad(v: QIn) -> QOut {
    var out: QOut;
    out.clip = vec4<f32>(v.pos, 0.0, 1.0);
    out.uv = v.uv;
    out.col = v.col;
    return out;
}

@fragment
fn fs_quad(in: QOut) -> @location(0) vec4<f32> {
    let t = textureSample(tex, smp, in.uv) * in.col;
    return vec4<f32>(clamp(t.rgb, vec3<f32>(0.0), vec3<f32>(1.0)), clamp(t.a, 0.0, 1.0));
}

@fragment
fn fs_quad_lin(in: QOut) -> @location(0) vec4<f32> {
    let t = textureSample(tex, smp, in.uv) * in.col;
    return vec4<f32>(pow(clamp(t.rgb, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(2.2)), clamp(t.a, 0.0, 1.0));
}

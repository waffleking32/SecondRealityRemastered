// ALKU smooth's glyph pass (spec §4.7 step 4): one instanced quad per glyph of the active
// block, drawn into an output-size R16Float coverage target with blend Max, cleared to 0.
// `pass.rs` writes the instances and binds `U`'s buffer (only its leading xform and size
// are read).
//
// Each instance is a glyph's padded atlas cell placed in reference units (u, v): `quad` is
// the cell's top-left and size in units, `rect` its texels in normalised atlas
// coordinates. The atlas holds a signed distance in units, negative inside, clamped to ±2.

struct G {
    // Reference units to NDC: sx, sy, ox, oy.
    xform: vec4<f32>,
    // The output's width and height, then unused lanes.
    misc: vec4<f32>,
};

@group(0) @binding(0) var<uniform> g: G;
@group(0) @binding(1) var atlas: texture_2d<f32>;
@group(0) @binding(2) var atlas_sampler: sampler;

struct V {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    // Reference units per output pixel.
    @location(2) @interpolate(flat) units_per_px: f32,
};


// A triangle strip of four corners: (0, 0), (1, 0), (0, 1), (1, 1).
@vertex
fn vs(
    @builtin(vertex_index) i: u32,
    @location(0) quad: vec4<f32>,
    @location(1) rect: vec4<f32>,
) -> V {
    let c = vec2<f32>(f32(i & 1u), f32(i >> 1u));
    let p = quad.xy + c * quad.zw;
    var out: V;
    out.pos = vec4<f32>(p * g.xform.xy + g.xform.zw, 0.0, 1.0);
    out.uv = rect.xy + c * rect.zw;
    // One output pixel is 2/(|sx|·w) units across and 2/(|sy|·h) down. Smooth's view is
    // always `band_transform`, which is isotropic, so the two are equal and this is exact
    // (`AlkuPass::draw` debug-asserts it); for an anisotropic view it would only be the
    // geometric mean.
    let px = 2.0 / (abs(g.xform.xy) * max(g.misc.xy, vec2<f32>(1.0)));
    out.units_per_px = sqrt(px.x * px.y);
    return out;
}

// The field at `uv`: one bilinear sample. The atlas is the exact distance to the traced
// outline (`srr_text`, round-3 ruling R3-T1), so it needs no smoothing: within a texel of
// a straight edge it is linear, and bilinear is exact there.
fn field(uv: vec2<f32>) -> f32 {
    return textureSample(atlas, atlas_sampler, uv).r;
}

// α = clamp(0.5 − d/s, 0, 1), s the units per output pixel: d/s is the distance to the
// edge in output pixels (the field is a distance in units), so α is a one-pixel ramp
// centred on the edge, equally sharp in every direction. s comes from the view, not
// from screen derivatives of d, so it is exact and the same on every GPU. The field is
// clamped at ±2 units, so s is capped at 4: past that (a view under 80 pixels wide) the
// ramp would not reach 0 at the clamp, and every padded quad would show as a grey box.
const MAX_UNITS_PER_PX: f32 = 4.0;

@fragment
fn fs(in: V) -> @location(0) vec4<f32> {
    let d = field(in.uv);
    let a = clamp(0.5 - d / min(in.units_per_px, MAX_UNITS_PER_PX), 0.0, 1.0);
    return vec4<f32>(a, 0.0, 0.0, 1.0);
}

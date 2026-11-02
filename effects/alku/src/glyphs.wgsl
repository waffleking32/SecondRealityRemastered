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
    // Atlas uv per reference unit, x and y.
    @location(1) per_unit: vec2<f32>,
    // Reference units per output pixel.
    @location(2) @interpolate(flat) units_per_px: f32,
};

// The radius, in reference units, the field is averaged over (see `field`).
const SMOOTH_RADIUS: f32 = 0.3;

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
    out.per_unit = rect.zw / quad.zw;
    // One output pixel is 2/(|sx|·w) units across and 2/(|sy|·h) down. Smooth's view is
    // always `band_transform`, which is isotropic, so the two are equal and this is exact
    // (`AlkuPass::draw` debug-asserts it); for an anisotropic view it would only be the
    // geometric mean.
    let px = 2.0 / (abs(g.xform.xy) * max(g.misc.xy, vec2<f32>(1.0)));
    out.units_per_px = sqrt(px.x * px.y);
    return out;
}

// The field at `uv`, averaged over a disc of SMOOTH_RADIUS units (the centre and eight
// points on its rim). The original glyphs are pixel art: their curves are staircases of
// 0.6-unit rows, which the 8x upsampling rounds but leaves as notches about a row wide
// and a quarter of a unit deep. The average fills those in. It leaves a straight edge
// exactly where it is, and a stroke whose half-width is at least the radius (a 1-line
// stroke is 0.6 units) keeps its edges; only corners round, by at most the radius.
fn field(uv: vec2<f32>, per_unit: vec2<f32>) -> f32 {
    var d = textureSample(atlas, atlas_sampler, uv).r;
    let r = SMOOTH_RADIUS * per_unit;
    let k = 0.70710678;
    d += textureSample(atlas, atlas_sampler, uv + vec2<f32>(r.x, 0.0)).r;
    d += textureSample(atlas, atlas_sampler, uv - vec2<f32>(r.x, 0.0)).r;
    d += textureSample(atlas, atlas_sampler, uv + vec2<f32>(0.0, r.y)).r;
    d += textureSample(atlas, atlas_sampler, uv - vec2<f32>(0.0, r.y)).r;
    d += textureSample(atlas, atlas_sampler, uv + k * r).r;
    d += textureSample(atlas, atlas_sampler, uv - k * r).r;
    d += textureSample(atlas, atlas_sampler, uv + k * vec2<f32>(r.x, -r.y)).r;
    d += textureSample(atlas, atlas_sampler, uv - k * vec2<f32>(r.x, -r.y)).r;
    return d / 9.0;
}

// α = clamp(0.5 − d/s, 0, 1), s the units per output pixel: d/s is the distance to the
// edge in output pixels (the field is a distance in units), so α is a one-pixel ramp
// centred on the edge, equally sharp in every direction. s comes from the view, not
// from screen derivatives of d, so it is exact and the same on every GPU; a field
// clamped at ±2 units is past the ramp for any view wider than 80 pixels.
@fragment
fn fs(in: V) -> @location(0) vec4<f32> {
    let d = field(in.uv, in.per_unit);
    let a = clamp(0.5 - d / in.units_per_px, 0.0, 1.0);
    return vec4<f32>(a, 0.0, 0.0, 1.0);
}

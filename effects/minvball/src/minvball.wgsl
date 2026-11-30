// MINVBALL's passes (spec §4.3–4.6). `srgb_decode` comes from srr-gpu's `srgb.wgsl`, prepended by
// `srr_gpu::srgb::with_wgsl`. Reference units are (x, 1.2·row) of the 320×200 screen; colours are
// 6-bit display values.
//
// - classic: `fs_classic`, one full-screen pass into the target: the grid's index under the pixel
//   centre, its palette entry (the fades already applied), /63, decoded.
// - smooth, into an effect-owned 4-sample `Rgba16Float` texture holding raw 6-bit values / 63:
//   `fs_floor` (the continuous ramp, black sky, α 0), the shadow quads (max α into the alpha,
//   so overlaps never darken toward black), `fs_darken` (`dst·(1 − dst α)`, α back to 0), the sphere
//   quads (premultiplied "over", sorted far to near); then `fs_composite` applies the palette
//   effect per pixel, /63, decodes, into the target.

struct U {
    // Reference units to NDC: `ndc = ref · view.xy + view.zw`.
    view: vec4<f32>,
    // Output pixel (y down) to reference units: `ref = px · to_ref.xy + to_ref.zw`.
    to_ref: vec4<f32>,
    // Classic's grid: (x0, row0, width, height) in cells.
    grid: vec4<f32>,
    // (fx multiplier, reference units per output pixel, -, -).
    misc: vec4<f32>,
    // The fx addend per channel (6-bit units): `out = clamp(v · mul + add, 0, 63)`.
    add: vec4<f32>,
    // Classic's 256 palette entries after the fades, 6-bit units.
    pal: array<vec4<f32>, 256>,
}

@group(0) @binding(0) var<uniform> u: U;

const ROW_UNITS: f32 = 1.2;
const HORIZON_ROW: f32 = 100.0;
const EYE_DEPTH: f32 = 36000.0;

fn to_reference(frag: vec2<f32>) -> vec2<f32> {
    return frag * u.to_ref.xy + u.to_ref.zw;
}

fn to_ndc(r: vec2<f32>) -> vec2<f32> {
    return r * u.view.xy + u.view.zw;
}

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    // One triangle covering the viewport.
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

// ---- classic ----

@group(1) @binding(0) var grid: texture_2d<u32>;

// Pixel centres can fall exactly on a cell edge (at 320×180, row = (py + 0.5)·10/9), where
// rounding differs between drivers; this bias, far above the rounding and far below a pixel,
// sends them to the cell after the edge on every device.
const CELL_BIAS: f32 = 1.0e-3;

@fragment
fn fs_classic(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let r = to_reference(pos.xy);
    let at = vec2<f32>(r.x, r.y / ROW_UNITS) + vec2<f32>(CELL_BIAS);
    let cell = vec2<i32>(floor(at)) - vec2<i32>(u.grid.xy);
    let size = vec2<i32>(u.grid.zw);
    let c = clamp(cell, vec2<i32>(0), size - vec2<i32>(1));
    let index = textureLoad(grid, c, 0).r;
    return vec4<f32>(srgb_decode(u.pal[index].rgb / 63.0), 1.0);
}

// ---- smooth: the raw pass ----

// Spec §4.4: `a = row − 100.5` at the pixel centre, `c = 64 − 256/(a + 4)`, `c²/256`; black above.
@fragment
fn fs_floor(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let row = to_reference(pos.xy).y / ROW_UNITS;
    let a = row - (HORIZON_ROW + 0.5);
    var v = 0.0;
    if a >= 0.0 {
        let c = 64.0 - 256.0 / (a + 4.0);
        v = c * c / 256.0;
    }
    // α 0: the shadows' max α starts from nothing.
    return vec4<f32>(vec3<f32>(v / 63.0), 0.0);
}

fn quad_corner(vi: u32) -> u32 {
    var c = array<u32, 6>(0u, 1u, 2u, 0u, 2u, 3u);
    return c[vi];
}

fn quad_local(c: u32) -> vec2<f32> {
    var l = array<vec2<f32>, 4>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0),
    );
    return l[c];
}

struct ShadowOut {
    @builtin(position) pos: vec4<f32>,
    // The floor disc's coordinates, −1..1 at the quad's edges; perspective-correct.
    @location(0) local: vec2<f32>,
    @location(1) @interpolate(flat) strength: f32,
}

// One instance a shadow: its four corners `(x_ref, y_ref, w, -)`; `c0.w` is the strength.
@vertex
fn vs_shadow(
    @builtin(vertex_index) vi: u32,
    @location(0) c0: vec4<f32>,
    @location(1) c1: vec4<f32>,
    @location(2) c2: vec4<f32>,
    @location(3) c3: vec4<f32>,
) -> ShadowOut {
    let k = quad_corner(vi);
    var corners = array<vec4<f32>, 4>(c0, c1, c2, c3);
    let c = corners[k];
    // Clip w is the depth (scaled): the hardware's perspective-correct interpolation.
    let w = c.z / EYE_DEPTH;
    var out: ShadowOut;
    out.pos = vec4<f32>(to_ndc(c.xy) * w, 0.0, w);
    out.local = quad_local(k);
    out.strength = c0.w;
    return out;
}

// Blended into the alpha only, by max (overlaps never multiply toward black): α is the
// strength with a smoothstep falloff over the outer half.
@fragment
fn fs_shadow(in: ShadowOut) -> @location(0) vec4<f32> {
    let r = length(in.local);
    let a = in.strength * (1.0 - smoothstep(0.5, 1.0, r));
    return vec4<f32>(0.0, 0.0, 0.0, a);
}

// Full-screen, blended `colour = dst · (1 − dst α)`, `α = 0`: the output is unused.
@fragment
fn fs_darken() -> @location(0) vec4<f32> {
    return vec4<f32>(0.0);
}

struct BallOut {
    @builtin(position) pos: vec4<f32>,
    // The fragment's offset from the centre, in reference units (y down).
    @location(0) local: vec2<f32>,
    // (radius in units, depth group, -, -).
    @location(1) @interpolate(flat) ball: vec4<f32>,
}

// One instance a sphere: (centre x, centre y, radius, depth group).
@vertex
fn vs_ball(@builtin(vertex_index) vi: u32, @location(0) b: vec4<f32>) -> BallOut {
    let px = u.misc.y;
    let local = quad_local(quad_corner(vi)) * (b.z + px);
    var out: BallOut;
    out.pos = vec4<f32>(to_ndc(b.xy + local), 0.0, 1.0);
    out.local = local;
    out.ball = vec4<f32>(b.z, b.w, 0.0, 0.0);
    return out;
}

// Spec §4.4's shading: `mix(edge, middle, max(n·L, 0)) + 18·max(n·H, 0)^32`, clamped at 63, with
// rim coverage `clamp((1 − r)·radius_px + 0.5, 0, 1)`; premultiplied.
@fragment
fn fs_ball(in: BallOut) -> @location(0) vec4<f32> {
    let radius = in.ball.x;
    let radius_px = radius / u.misc.y;
    let d = in.local / radius;
    let r = length(d);
    let cov = clamp((1.0 - r) * radius_px + 0.5, 0.0, 1.0);
    if cov <= 0.0 {
        discard;
    }
    let rr = min(r, 1.0);
    let n = vec3<f32>(d * (rr / max(r, 1e-6)), sqrt(max(0.0, 1.0 - rr * rr)));
    let l = normalize(vec3<f32>(-0.4, -0.6, 0.7));
    let h = normalize(l + vec3<f32>(0.0, 0.0, 1.0));
    let k = (100.0 + 9.0 * in.ball.y) / 256.0;
    let middle = vec3<f32>(16.0, 55.0 * k, 60.0 * k);
    let edge = vec3<f32>(8.0, 40.0 * k, 45.0 * k);
    let diffuse = max(dot(n, l), 0.0);
    let spec = 18.0 * pow(max(dot(n, h), 0.0), 32.0);
    let colour = min(mix(edge, middle, diffuse) + vec3<f32>(spec), vec3<f32>(63.0));
    return vec4<f32>(colour / 63.0 * cov, cov);
}

// ---- smooth: the composite ----

@group(1) @binding(0) var raw: texture_2d<f32>;

@fragment
fn fs_composite(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let v = textureLoad(raw, vec2<i32>(pos.xy), 0).rgb * 63.0;
    let out = clamp(v * u.misc.x + u.add.rgb, vec3<f32>(0.0), vec3<f32>(63.0));
    return vec4<f32>(srgb_decode(out / 63.0), 1.0);
}

// 3DSINFLD's passes (spec §4.3, §4.6, §4.8). `srgb_decode` comes from srr-gpu's `srgb.wgsl`,
// prepended by `srr_gpu::srgb::with_wgsl`. Reference units are (x, 1.2·row) of the 320×200
// screen; colours are 6-bit display values.
//
// - classic: `fs_classic`, one full-screen pass into the target: the grid's index under the pixel
//   centre, its palette entry, /63, decoded.
// - smooth: the instanced terrain patches (33 × 33 vertices, 48 bytes apart), depth-tested, into
//   the target's samples. `vs_terrain` places each vertex on the ground `ground_z(h, j)` through
//   the march's pinhole; `fs_terrain` evaluates the colour formula, the relief light and the far
//   fade at the fragment's world point. Before it, `fs_sky` paints the night sky full-screen into
//   the same samples, below the terrain (no depth test or write).
//   Nothing on smooth's colour path is quantised, so its gradients show no bands: the palette
//   entries are real and interpolated by the real index, and the light's slope is interpolated
//   between words.

struct U {
    // Reference units to NDC: `ndc = ref · view.xy + view.zw`.
    view: vec4<f32>,
    // Output pixel (y down) to reference units: `ref = px · to_ref.xy + to_ref.zw`.
    to_ref: vec4<f32>,
    // Classic's grid: (a0, row0, cols, rows) in cells.
    grid: vec4<f32>,
    // Smooth's eye: (P mod 65,536, Q mod 65,536) in bytes, (cos ψ, sin ψ).
    eye: vec4<f32>,
    // (shift in rows, the sky's fade 0..1, -, -).
    misc: vec4<f32>,
    // The light in world (X, Y, up), unit length; w is 1 / its up component.
    light: vec4<f32>,
    // Palette entries 0..127, 6-bit units: classic's integers, or smooth's reals.
    pal: array<vec4<f32>, 128>,
}

@group(0) @binding(0) var<uniform> u: U;

const ROW_UNITS: f32 = 1.2;

fn to_reference(frag: vec2<f32>) -> vec2<f32> {
    return frag * u.to_ref.xy + u.to_ref.zw;
}

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    // One triangle covering the viewport.
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

// ---- classic ----

@group(1) @binding(0) var grid: texture_2d<u32>;

// Pixel centres can fall exactly on a cell edge, where rounding differs between drivers; this
// bias, far above the rounding and far below a pixel, sends them to the cell after the edge on
// every device.
const CELL_BIAS: f32 = 1.0e-3;
// A cell is one original column, 2 units wide, by one row.
const CELL_W: f32 = 2.0;

@fragment
fn fs_classic(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let r = to_reference(pos.xy);
    let at = vec2<f32>(r.x / CELL_W, r.y / ROW_UNITS) + vec2<f32>(CELL_BIAS);
    let cell = vec2<i32>(floor(at)) - vec2<i32>(u.grid.xy);
    let size = vec2<i32>(u.grid.zw);
    let c = clamp(cell, vec2<i32>(0), size - vec2<i32>(1));
    // Classic's indices are the march's 0..127 (`dl >> 1`).
    let index = min(textureLoad(grid, c, 0).r, 127u);
    return vec4<f32>(srgb_decode(u.pal[index].rgb / 63.0), 1.0);
}

// ---- smooth ----

// The averaged tables (spec §4.6), 32,768 words each: (height, the light's slope per word, which
// is the table's mean slope over the 256 words around the word).
@group(1) @binding(0) var<storage, read> w1: array<vec2<f32>>;
@group(1) @binding(1) var<storage, read> w2: array<vec2<f32>>;

const WORDS: f32 = 32768.0;
const PI: f32 = 3.14159265358979;
// φ = 2π·177/1024: W2 is walked at `r + 177`.
const SIN_PHI: f32 = 0.884797098431;
const COS_PHI: f32 = 0.465976495768;
const STEP_BYTES: f32 = 160.0;
const Z_PER_H: f32 = 15.36;
const FOCAL: f32 = 320.0;
const PRINCIPAL_X: f32 = 161.0;
const HORIZON_ROW: f32 = 79.5;
const GROUND_OFFSET: f32 = 240.0;
const COLOUR_OFFSET: f32 = 140.0;
const MAX_INDEX: f32 = 127.0;
const J_FADE: f32 = 168.0;
const J_MAX: f32 = 192.0;
const NEAR: f32 = 50.0;
const FAR: f32 = 31000.0;
// The mesh: 48-byte squares, 33 vertices a patch side.
const CELL_BYTES: f32 = 48.0;
const PATCH_SIDE: u32 = 33u;

// `THELOOP.INC`'s zwave, continuous: `16·sin(2π·3j/192)`.
fn zwave(j: f32) -> f32 {
    return 16.0 * sin(j * PI * 2.0 * 3.0 / 192.0);
}

// The march's drop `d(n)`: one unit a label; past 64 a label is two steps.
fn drop_units(j: f32) -> f32 {
    return select(64.0 + (j - 64.0) * 0.5, j, j <= 64.0);
}

// One averaged table at word `w`: (value, slope per word), both linear between words, wrapping.
fn sample_w1(w: f32) -> vec2<f32> {
    let x = w - floor(w / WORDS) * WORDS;
    let i = min(u32(x), 32767u);
    let f = x - f32(i);
    let a = w1[i];
    let b = w1[(i + 1u) & 32767u];
    return a + f * (b - a);
}

fn sample_w2(w: f32) -> vec2<f32> {
    let x = w - floor(w / WORDS) * WORDS;
    let i = min(u32(x), 32767u);
    let f = x - f32(i);
    let a = w2[i];
    let b = w2[(i + 1u) & 32767u];
    return a + f * (b - a);
}

// Table (P, Q) of the eye-relative world offset `d` (bytes).
fn table_point(d: vec2<f32>) -> vec2<f32> {
    return u.eye.xy + vec2<f32>(d.x, -SIN_PHI * d.x + COS_PHI * d.y);
}

// (lateral, forward) of the eye-relative world offset `d`.
fn view_axes(d: vec2<f32>) -> vec2<f32> {
    let c = u.eye.z;
    let s = u.eye.w;
    // right = (cos ψ, −sin ψ), forward = (sin ψ, cos ψ).
    return vec2<f32>(d.x * c - d.y * s, d.x * s + d.y * c);
}

struct TerrainOut {
    @builtin(position) pos: vec4<f32>,
    // The eye-relative world offset (bytes).
    @location(0) world: vec2<f32>,
    // The forward depth in steps.
    @location(1) j: f32,
}

@vertex
fn vs_terrain(@builtin(vertex_index) vi: u32, @location(0) origin: vec2<f32>) -> TerrainOut {
    let d = origin + vec2<f32>(f32(vi % PATCH_SIDE), f32(vi / PATCH_SIDE)) * CELL_BYTES;
    let pq = table_point(d);
    let h = sample_w1(pq.x * 0.5).x + sample_w2(pq.y * 0.5).x;
    let lf = view_axes(d);
    let f = lf.y;
    let j = f / STEP_BYTES;
    let z = Z_PER_H * (h - GROUND_OFFSET + zwave(j) + drop_units(j));
    // The pinhole, times w = F: x_ref·F = 161F + 320L, row·F = (79.5 + shift)F − (320/1.2)Z,
    // so (x, 1.2·row)·F = (161F + 320L, 1.2(79.5 + shift)F − 320Z).
    let ref_f = vec2<f32>(
        PRINCIPAL_X * f + FOCAL * lf.x,
        ROW_UNITS * (HORIZON_ROW + u.misc.x) * f - FOCAL * z,
    );
    var out: TerrainOut;
    out.pos = vec4<f32>(
        ref_f * u.view.xy + u.view.zw * f,
        FAR / (FAR - NEAR) * (f - NEAR),
        f,
    );
    out.world = d;
    out.j = j;
    return out;
}

@fragment
fn fs_terrain(in: TerrainOut) -> @location(0) vec4<f32> {
    let j = in.j;
    if j > J_MAX {
        discard;
    }
    let pq = table_point(in.world);
    let a = sample_w1(pq.x * 0.5);
    let b = sample_w2(pq.y * 0.5);
    let h = a.x + b.x;
    // The colour formula, clamped where classic wraps to the dark entries.
    let v = h + zwave(j) - GROUND_OFFSET + COLOUR_OFFSET - j / 8.0;
    let index = clamp((v + 256.0) * 0.5, 0.0, MAX_INDEX);
    let i = u32(floor(index));
    let colour = mix(u.pal[i].rgb, u.pal[min(i + 1u, 127u)].rgb, index - f32(i));
    // ∇h per byte in world X and Y, then the surface normal with Z = 15.36·h.
    let d1 = a.y * 0.5;
    let d2 = b.y * 0.5;
    let g = vec2<f32>(d1 - SIN_PHI * d2, COS_PHI * d2) * Z_PER_H;
    let n = normalize(vec3<f32>(-g, 1.0));
    // Flat ground keeps the palette's value.
    let lit = 0.6 + 0.4 * max(0.0, dot(n, u.light.xyz)) * u.light.w;
    let fade = 1.0 - smoothstep(J_FADE, J_MAX, j);
    let c = min(colour * lit, vec3<f32>(63.0)) * fade;
    return vec4<f32>(srgb_decode(c / 63.0), 1.0);
}

// ---- smooth's sky ----

// 6-bit colours: near-black at the top of the output, a faint deep-blue glow at the horizon row.
const SKY_TOP: vec3<f32> = vec3<f32>(0.0, 0.25, 1.0);
const SKY_GLOW: vec3<f32> = vec3<f32>(2.0, 3.0, 10.0);
// The glow's falloff above the horizon, in 200-line rows.
const SKY_ROWS: f32 = 45.0;

@fragment
fn fs_sky(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let row = to_reference(pos.xy).y / ROW_UNITS;
    let top = u.to_ref.w / ROW_UNITS;
    let horizon = HORIZON_ROW + u.misc.x;
    // 0 at the output's top edge (or anywhere far above the horizon), 1 at the horizon and below.
    let above = max(horizon - row, 0.0);
    let span = max(horizon - top, 1.0);
    let g = exp(-above / SKY_ROWS) * smoothstep(0.0, 1.0, 1.0 - above / span);
    let c = mix(SKY_TOP, SKY_GLOW, g) * u.misc.y;
    return vec4<f32>(srgb_decode(c / 63.0), 1.0);
}

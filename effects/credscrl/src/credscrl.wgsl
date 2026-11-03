// CRED's and ENDSCRL's passes (spec §4.4, §4.5). `pass.rs` writes the uniform block `U`
// once per draw and binds, per pipeline, only what its entry points read:
//
// - the glyph pass (`vs_glyph`, `fs_glyph`): `u`, `atlas`, `atlas_sampler`;
// - CRED's composite (`vs_full`, `fs_cred`): `u`, the pictures, captions, palettes and
//   backdrops, and group 1's coverage;
// - ENDSCRL's composite (`vs_full`, `fs_endscrl`): `u`, the rows, and group 1's coverage.
//
// Coordinates: `u.view` maps an output pixel position (y down) to units, `p·k + c`: CRED's
// 320 × 240-unit screen or ENDSCRL's 640 × 480, a display row 1.2 units in both. Colours
// are 6-bit display values, formed and blended in display units, then decoded
// (`srgb_decode(v/63)`, prepended by `srr_gpu::srgb::with_wgsl`).

const ROW_UNITS: f32 = 1.2;
// TECHNO's tie nudge for classic's cell floors: a pixel centre exactly on a cell edge goes
// to the same cell on every GPU.
const TIE_BIAS: f32 = 1.0 / 256.0;
// The radius, in units, the glyph field is averaged over (ALKU's AK-S2).
const SMOOTH_RADIUS: f32 = 0.3;

// CRED.
const PICTURE_W: i32 = 160;
const PICTURE_H: i32 = 100;
const PICTURE_LEFT: i32 = 80;
const COLOUR_OFFSET: u32 = 16u;
const CAPTION_W: i32 = 320;
const CAPTION_ROWS: i32 = 100;
const HOLD_SPLIT: i32 = 100;
const PICTURE_UNITS_H: f32 = 120.0;
const CAPTION_WHITE: f32 = 63.0;
// The backdrop (ruling CR-M1, `backdrop.rs`): JL-M2's desaturation and gain.
const BACKDROP_SATURATION: f32 = 0.7;
const SCREEN_CENTRE: vec2<f32> = vec2<f32>(160.0, 120.0);

// ENDSCRL.
const ROW_WORDS: i32 = 40;
const ENDSCRL_W: i32 = 640;
const TEXT_GREY: f32 = 60.0;

struct U {
    // Output pixel to units: kx, ky, cx, cy.
    view: vec4<f32>,
    // Units to NDC (the glyph pass): sx, sy, ox, oy.
    ndc: vec4<f32>,
    // The output's width and height in pixels, units per pixel, 1 when the coverage target
    // holds this frame's text.
    size: vec4<f32>,
    // x: 1 classic; y: 1 when anything is on screen; z: the screen (CRED); w: unused.
    mode: vec4<i32>,
    // Classic's whole numbers. CRED: dx·k_x and rise·k_y rounded away from the hold
    // (sign·⌈|·|⌉, `classic_offset`). ENDSCRL: ⌈1 + v·(n − 1)⌉ (`classic_lead`), the table's
    // row count.
    ints: vec4<i32>,
    // CRED smooth: the picture's left edge (units), the backdrop's gain, its stretch x and y.
    // ENDSCRL: rows per output pixel.
    motion: vec4<f32>,
    // The glyph pass's offset of every instance, in units.
    glyph: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var atlas: texture_2d<f32>;
@group(0) @binding(2) var atlas_sampler: sampler;
// The picture's index in r, 1 where it is artwork (0 on its background) in g.
@group(0) @binding(3) var pictures: texture_2d_array<u32>;
@group(0) @binding(4) var captions: texture_2d_array<u32>;
@group(0) @binding(5) var<storage, read> palettes: array<u32>;
@group(0) @binding(6) var backdrops: texture_2d_array<f32>;
@group(0) @binding(7) var backdrop_sampler: sampler;
@group(0) @binding(8) var<storage, read> rows: array<u32>;
@group(1) @binding(0) var coverage: texture_2d<f32>;

// ---- The glyph pass ----

struct G {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    // Atlas uv per unit, x and y.
    @location(1) per_unit: vec2<f32>,
};

// One instanced quad per glyph: `quad` is its padded atlas cell's top-left and size in
// units (before `u.glyph`'s offset), `rect` its texels in normalised atlas coordinates. A
// triangle strip of the corners (0, 0), (1, 0), (0, 1), (1, 1).
@vertex
fn vs_glyph(
    @builtin(vertex_index) i: u32,
    @location(0) quad: vec4<f32>,
    @location(1) rect: vec4<f32>,
) -> G {
    let c = vec2<f32>(f32(i & 1u), f32(i >> 1u));
    let p = quad.xy + u.glyph.xy + c * quad.zw;
    var out: G;
    out.pos = vec4<f32>(p * u.ndc.xy + u.ndc.zw, 0.0, 1.0);
    out.uv = rect.xy + c * rect.zw;
    out.per_unit = rect.zw / quad.zw;
    return out;
}

// The field at `uv`, averaged over a disc of SMOOTH_RADIUS units: the centre and eight
// points on its rim (ALKU's `glyphs.wgsl`, ruling AK-S2). It fills the notches the pixel
// art's rows leave after the 8× upsampling; straight edges stay where they are.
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

// α = clamp(0.5 − d/s, 0, 1), s the units per output pixel from the view (ruling AK-S1:
// exact, and the same on every GPU, where fwidth(d) is not). Both parts' views are
// isotropic (`fit_inside`), so s is exact for a distance field.
@fragment
fn fs_glyph(in: G) -> @location(0) vec4<f32> {
    let d = field(in.uv, in.per_unit);
    let a = clamp(0.5 - d / u.size.z, 0.0, 1.0);
    return vec4<f32>(a, 0.0, 0.0, 1.0);
}

// ---- The composites ----

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

fn units(p: vec2<f32>) -> vec2<f32> {
    return p * u.view.xy + u.view.zw;
}

// The coverage target's α at this pixel, 0 when it holds no text.
fn text_alpha(p: vec2<f32>) -> f32 {
    if (u.size.w < 0.5) {
        return 0.0;
    }
    return textureLoad(coverage, vec2<i32>(p), 0).r;
}

// A screen's 6-bit palette entry (packed r | g << 8 | b << 16).
fn palette6(screen: u32, index: u32) -> vec3<f32> {
    let e = palettes[screen * 256u + (index & 255u)];
    return vec3<f32>(f32(e & 255u), f32((e >> 8u) & 255u), f32((e >> 16u) & 255u));
}

// CRED classic: the original's cell (⌊x⌋, ⌊y/1.2⌋); above the split the picture slid by
// ints.x, below it the caption plane's row r − s′, s′ = 100 + ints.y; else 0. Both offsets
// are dx·k_x and rise·k_y rounded away from the hold (sign·⌈|·|⌉). The DAC entry is decoded.
fn cred_classic(r: vec2<f32>) -> vec3<f32> {
    let screen = u32(u.mode.z);
    let x = i32(floor(r.x + TIE_BIAS));
    let row = i32(floor(r.y / ROW_UNITS + TIE_BIAS));
    let split = HOLD_SPLIT + u.ints.y;
    var index = 0u;
    if (row < split) {
        let px = x - PICTURE_LEFT - u.ints.x;
        if (row >= 0 && row < PICTURE_H && px >= 0 && px < PICTURE_W) {
            index = textureLoad(pictures, vec2<i32>(px, row), screen, 0).r + COLOUR_OFFSET;
        }
    } else {
        let line = row - split;
        if (line < CAPTION_ROWS && x >= 0 && x < CAPTION_W) {
            index = textureLoad(captions, vec2<i32>(x, line), screen, 0).r;
        }
    }
    return srgb_decode(palette6(screen, index) / 63.0);
}

// A picture texel's colour, linear, and 1 where it is artwork (its background is black, so
// the colour is premultiplied); taps clamp to the picture's own edge.
fn picture_tap(t: vec2<i32>, screen: u32) -> vec4<f32> {
    let c = clamp(t, vec2<i32>(0), vec2<i32>(PICTURE_W - 1, PICTURE_H - 1));
    let texel = textureLoad(pictures, c, screen, 0);
    let colour = srgb_decode(palette6(screen, texel.r + COLOUR_OFFSET) / 63.0);
    return vec4<f32>(colour, f32(texel.g));
}

// Catmull-Rom weights for taps −1, 0, 1, 2 at fraction t.
fn catmull_rom(t: f32) -> vec4<f32> {
    let t2 = t * t;
    let t3 = t2 * t;
    return 0.5 * vec4<f32>(
        -t3 + 2.0 * t2 - t,
        3.0 * t3 - 5.0 * t2 + 2.0,
        -3.0 * t3 + 4.0 * t2 + t,
        t3 - t2,
    );
}

// The picture at texel position s (LOGOS's `filtered`, ruling SR1/CR3): Catmull-Rom over
// 4×4 decoded taps, clamped per channel to the 2×2 nearest taps' range (de-ringing). The
// artwork's opacity is filtered the same way, as premultiplied alpha.
fn picture_filtered(s: vec2<f32>, screen: u32) -> vec4<f32> {
    let q = s - 0.5;
    let base = floor(q);
    let wx = catmull_rom(q.x - base.x);
    let wy = catmull_rom(q.y - base.y);
    let b = vec2<i32>(base);
    var sum = vec4<f32>(0.0);
    var lo = vec4<f32>(1.0e9);
    var hi = vec4<f32>(-1.0e9);
    for (var j = 0; j < 4; j++) {
        var row = vec4<f32>(0.0);
        for (var i = 0; i < 4; i++) {
            let c = picture_tap(b + vec2<i32>(i - 1, j - 1), screen);
            row += wx[i] * c;
            if ((i == 1 || i == 2) && (j == 1 || j == 2)) {
                lo = min(lo, c);
                hi = max(hi, c);
            }
        }
        sum += wy[j] * row;
    }
    return clamp(sum, lo, hi);
}

// The share of the output pixel's footprint (k units across, centred on r) inside
// [lo, hi), per axis.
fn overlap(r: f32, k: f32, lo: f32, hi: f32) -> f32 {
    return clamp((min(r + 0.5 * k, hi) - max(r - 0.5 * k, lo)) / k, 0.0, 1.0);
}

// The ambient backdrop (ruling CR-M1) in display units: the blurred picture stretched about
// the screen's centre to cover the output, desaturated toward its luma and scaled by the
// gain (the screen's, × the share of the picture on screen).
fn backdrop(r: vec2<f32>, screen: u32) -> vec3<f32> {
    let texel = vec2<f32>(
        (r.x - SCREEN_CENTRE.x) / u.motion.z + f32(PICTURE_W) * 0.5,
        (r.y - SCREEN_CENTRE.y) / u.motion.w / ROW_UNITS + f32(PICTURE_H) * 0.5,
    );
    let uv = texel / vec2<f32>(f32(PICTURE_W), f32(PICTURE_H));
    let s = textureSampleLevel(backdrops, backdrop_sampler, uv, screen, 0.0).rgb;
    let luma = dot(s, vec3<f32>(0.2126, 0.7152, 0.0722));
    return mix(vec3<f32>(luma), s, BACKDROP_SATURATION) * u.motion.y;
}

// CRED smooth: the backdrop; over it the picture, de-ringed Catmull-Rom, its premultiplied
// artwork times its analytic rectangle coverage (in linear light, as its taps); over that,
// in display units, the caption's α of white (63/63); then decoded. The picture and the
// caption never overlap.
fn cred_smooth(p: vec2<f32>, r: vec2<f32>) -> vec3<f32> {
    let screen = u32(u.mode.z);
    var lin = vec3<f32>(0.0);
    if (u.motion.y > 0.0) {
        lin = srgb_decode(backdrop(r, screen));
    }
    let left = u.motion.x;
    let cov = overlap(r.x, u.view.x, left, left + f32(PICTURE_W))
        * overlap(r.y, u.view.y, 0.0, PICTURE_UNITS_H);
    if (cov > 0.0) {
        let s = vec2<f32>(r.x - left, r.y / ROW_UNITS);
        let c = picture_filtered(s, screen);
        lin = c.rgb * cov + lin * (1.0 - c.a * cov);
    }
    var d = srgb_encode(max(lin, vec3<f32>(0.0)));
    d = mix(d, vec3<f32>(CAPTION_WHITE / 63.0), text_alpha(p));
    return srgb_decode(clamp(d, vec3<f32>(0.0), vec3<f32>(1.0)));
}

@fragment
fn fs_cred(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    if (u.mode.y == 0) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let r = units(pos.xy);
    if (u.mode.x == 1) {
        return vec4<f32>(cred_classic(r), 1.0);
    }
    return vec4<f32>(cred_smooth(pos.xy, r), 1.0);
}

// The grey DAC: value 1 = 20, 2 = 40, 3 = 60 (6-bit); 0 black.
fn grey(v: u32) -> f32 {
    return f32(min(v, 3u)) * 20.0;
}

// ENDSCRL classic: output row d rows above the bottom edge shows global row
// g = ⌈1 + v·(n − 1)⌉ − ⌈d⌉ (spec §4.3; the lead rounds toward leaving, so the last ink
// row is gone at step 11,175 for every H), column ⌊x⌋, through the grey DAC.
fn endscrl_classic(p: vec2<f32>) -> f32 {
    let r = units(p);
    let x = i32(floor(r.x + TIE_BIAS));
    let d = (u.size.y - p.y) * u.motion.x;
    let g = u.ints.x - i32(ceil(d - TIE_BIAS));
    if (x < 0 || x >= ENDSCRL_W || g < 0 || g >= u.ints.y) {
        return 0.0;
    }
    let word = rows[g * ROW_WORDS + x / 16];
    let v = (word >> (2u * u32(x % 16))) & 3u;
    return grey(v);
}

@fragment
fn fs_endscrl(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    if (u.mode.y == 0) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    var v: f32;
    if (u.mode.x == 1) {
        v = endscrl_classic(pos.xy);
    } else {
        v = text_alpha(pos.xy) * TEXT_GREY;
    }
    return vec4<f32>(srgb_decode(vec3<f32>(v / 63.0)), 1.0);
}

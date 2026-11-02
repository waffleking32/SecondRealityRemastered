// LNS&ZOOM's full-screen pass (spec §4.3-§4.8). `pass.rs` writes `U` and
// the palette; `srgb_encode`/`srgb_decode` are prepended by `with_wgsl`.
//
// Coordinates: an output pixel's centre maps to reference units (ux, uy),
// 320 × 240 for the 4:3 frame; the original pixel coordinates are
// (ux, uy / 1.2). All palette arithmetic is in 6-bit display units.

struct Smooth {
    // phase (0 black, 1 picture, 2 rot, 3 white), wipe n, -, φ
    a: vec4<f32>,
    // the ball's centre (units), its fade-in, the picture's LOD
    b: vec4<f32>,
    // Xp, Yp, XA, YA
    rot: vec4<f32>,
    // flash, whitening a, rotpic's LOD, -
    c: vec4<f32>,
};

struct U {
    // scale.xy, offset.xy: units to NDC.
    view: vec4<f32>,
    // width, height, units a pixel, 1 = smooth
    misc: vec4<f32>,
    // classic's grid: x0, y0, w, h
    grid: vec4<i32>,
    s: Smooth,
};

@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var<uniform> pal: array<vec4<f32>, 256>;
@group(0) @binding(2) var grid: texture_2d<u32>;
@group(0) @binding(3) var picture: texture_2d<f32>;
@group(0) @binding(4) var picture_sampler: sampler;
@group(0) @binding(5) var rotpic: texture_2d<f32>;
@group(0) @binding(6) var rotpic_sampler: sampler;

const ROW: f32 = 1.2;
// Some output pixel centres land exactly on a cell boundary (180×320 is
// 16/9 units a pixel), where f32 rounding would pick the cell differently per
// GPU. Classic nudges its cell lookups off such ties.
const TIE_BIAS: f32 = 1.0 / 256.0;
// The painted bounds' pixel centres (spec §4.7).
const PAINT_LO: vec2<f32> = vec2<f32>(47.5, 6.5);
const PAINT_HI: vec2<f32> = vec2<f32>(282.5, 189.5);
// The sphere (spec §4.3).
const RADIUS: f32 = 60.0;
const IOR: f32 = 1.235;
const T1: vec3<f32> = vec3<f32>(0.0, 5.0, 15.0);
const T2: vec3<f32> = vec3<f32>(0.0, 7.0, 26.0);
const T3: vec3<f32> = vec3<f32>(0.0, 9.0, 37.0);
const SPOT: vec3<f32> = vec3<f32>(0.68, -0.43, 0.59);
const RIM_LIGHT: vec3<f32> = vec3<f32>(0.6, 0.7, 1.0);
// `ASM.ASM`'s aspect: the row step is 307/256 of the column step.
const ASPECT: f32 = 307.0 / 256.0;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

fn decode6(c: vec3<f32>) -> vec3<f32> {
    return srgb_decode(clamp(c, vec3<f32>(0.0), vec3<f32>(63.0)) / 63.0);
}

fn encode6(c: vec3<f32>) -> vec3<f32> {
    return 63.0 * srgb_encode(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)));
}

// Classic: the cell's palette colour, black outside the grid.
fn classic(r: vec2<f32>) -> vec3<f32> {
    let cell = vec2<i32>(floor(vec2<f32>(r.x, r.y / ROW) + TIE_BIAS)) - u.grid.xy;
    if (any(cell < vec2<i32>(0)) || any(cell >= u.grid.zw)) {
        return vec3<f32>(0.0);
    }
    let index = textureLoad(grid, cell, 0).r;
    return decode6(pal[index].rgb);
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

// Catmull-Rom at level `level`, as nine bilinear taps: `pos` in level-0
// texels (a texel's centre at i + 0.5).
fn catmull9(t: texture_2d<f32>, s: sampler, pos: vec2<f32>, level: i32) -> vec3<f32> {
    let dims = vec2<f32>(textureDimensions(t, level));
    let full = vec2<f32>(textureDimensions(t, 0));
    let q = pos * dims / full - 0.5;
    let b = floor(q);
    let f = q - b;
    let wx = catmull_rom(f.x);
    let wy = catmull_rom(f.y);
    let mx = wx.y + wx.z;
    let my = wy.y + wy.z;
    let tx = vec3<f32>(b.x - 0.5, b.x + 0.5 + wx.z / mx, b.x + 2.5) / dims.x;
    let ty = vec3<f32>(b.y - 0.5, b.y + 0.5 + wy.z / my, b.y + 2.5) / dims.y;
    let kx = vec3<f32>(wx.x, mx, wx.w);
    let ky = vec3<f32>(wy.x, my, wy.w);
    var sum = vec3<f32>(0.0);
    for (var j = 0; j < 3; j++) {
        var row = vec3<f32>(0.0);
        for (var i = 0; i < 3; i++) {
            row += kx[i] * textureSampleLevel(t, s, vec2<f32>(tx[i], ty[j]), f32(level)).rgb;
        }
        sum += ky[j] * row;
    }
    return sum;
}

// Catmull-Rom at a fractional LOD: the two nearest levels, blended.
fn filtered(t: texture_2d<f32>, s: sampler, pos: vec2<f32>, lod: f32) -> vec3<f32> {
    let top = f32(textureNumLevels(t) - 1u);
    let l = clamp(lod, 0.0, top);
    let l0 = floor(l);
    var c = catmull9(t, s, pos, i32(l0));
    if (l > l0) {
        c = mix(c, catmull9(t, s, pos, i32(l0) + 1), l - l0);
    }
    // Catmull-Rom overshoots; keep it displayable.
    return clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
}

// The wipe's coverage at picture position `q` (already clamped): the row's
// span after n frames (spec §4.2), box-filtered over one output pixel.
fn wipe(q: vec2<f32>) -> f32 {
    let b = i32(floor(q.y));
    let f0 = f32(170 * 64 + (100 - b) * 50) / 64.0;
    let a1 = f32((19 + b / 5 + 4) & ~7) / 64.0;
    let a2 = f32((-(19 + (199 - b) / 5 + 4)) & ~7) / 64.0;
    let last = 6.0 * u.s.a.y - 1.0;
    let start = f0 + last * a2;
    let end = f0 + last * a1 + 1.0;
    let p = u.misc.z;
    return clamp((min(end, q.x + 0.5 * p) - max(start, q.x - 0.5 * p)) / p, 0.0, 1.0);
}

// The face at picture position `q`: clamped to the painted bounds, revealed
// by the wipe, filtered in linear light.
fn face(q: vec2<f32>) -> vec3<f32> {
    let c = clamp(q, PAINT_LO, PAINT_HI);
    let mask = wipe(c);
    if (mask <= 0.0) {
        return vec3<f32>(0.0);
    }
    return mask * filtered(picture, picture_sampler, c, u.s.b.w);
}

// The glass ball over the face (spec §4.3), `r` in units. The face under
// the ball is sampled only where the ball does not cover it fully.
fn lens(r: vec2<f32>) -> vec3<f32> {
    let centre = u.s.b.xy;
    let d = r - centre;
    let rho = length(d);
    let p = u.misc.z;
    let cover = clamp((RADIUS - rho) / p + 0.5, 0.0, 1.0) * u.s.b.z;
    if (cover <= 0.0) {
        return face(vec2<f32>(r.x, r.y / ROW));
    }
    // Inside the rim for the optics: the AA band uses the rim's values.
    let rc = min(rho, RADIUS - 1e-3);
    let dir = select(vec2<f32>(1.0, 0.0), d / rho, rho > 1e-6);
    let dd = dir * rc;
    let h = sqrt(RADIUS * RADIUS - rc * rc);
    let entry = vec3<f32>(dd, h);
    let n = entry / RADIUS;
    let inside = refract(vec3<f32>(0.0, 0.0, -1.0), n, 1.0 / IOR);
    let exit = entry - 2.0 * dot(entry, inside) * inside;
    let leave = refract(inside, -exit / RADIUS, IOR);
    let hit = exit + leave * ((-RADIUS - exit.z) / leave.z);
    let at = centre + hit.xy;
    let seen = face(vec2<f32>(at.x, at.y / ROW));
    // The original's tint arithmetic, in display units.
    let shown = encode6(seen);
    let rim = smoothstep(0.65, 0.98, rc / RADIUS);
    let ndh = max(0.0, dot(n, normalize(SPOT)));
    let tint = T1 + (T2 - T1) * rim + (T3 - T1) * pow(ndh, 60.0);
    let g = min(vec3<f32>(63.0), shown + tint) - shown * (1.0 - u.s.a.w);
    // The added light: a glint and a Fresnel rim (Schlick).
    let f0 = pow((IOR - 1.0) / (IOR + 1.0), 2.0);
    let fresnel = f0 + (1.0 - f0) * pow(1.0 - h / RADIUS, 5.0);
    let glass = decode6(g) + 0.8 * pow(ndh, 400.0) + 0.25 * fresnel * RIM_LIGHT;
    if (cover >= 1.0) {
        return glass;
    }
    return mix(face(vec2<f32>(r.x, r.y / ROW)), glass, cover);
}

// The rotozoomer (spec §4.5) at reference position (px, py).
fn rotozoom(px: f32, py: f32) -> vec3<f32> {
    let k = u.s.rot;
    let row = (py + 1.0) / 2.0;
    let col = (px + 1.0) / 2.0;
    let uu = k.x + row * k.z * ASPECT / 1024.0 + col * k.w / 1024.0;
    let vv = k.y + row * k.w * ASPECT / 1024.0 - col * k.z / 1024.0;
    let t = vec2<f32>(uu, vv);
    let wrapped = t - 256.0 * floor(t / 256.0);
    let c = encode6(filtered(rotpic, rotpic_sampler, wrapped, u.s.c.z));
    let flashed = min(vec3<f32>(63.0), c + u.s.c.x);
    let a = u.s.c.y;
    return decode6(flashed * (63.0 - a) / 63.0 + a);
}

@fragment
fn fs(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let size = u.misc.xy;
    let ndc = vec2<f32>(frag.x / size.x * 2.0 - 1.0, 1.0 - frag.y / size.y * 2.0);
    let r = (ndc - u.view.zw) / u.view.xy;
    if (u.misc.w < 0.5) {
        return vec4<f32>(classic(r), 1.0);
    }
    let phase = u32(u.s.a.x + 0.5);
    var c = vec3<f32>(0.0);
    if (phase == 1u) {
        c = lens(r);
    } else if (phase == 2u) {
        c = rotozoom(r.x, r.y / ROW);
    } else if (phase == 3u) {
        c = vec3<f32>(1.0);
    }
    return vec4<f32>(c, 1.0);
}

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
    // flash, whitening a, rotpic's LOD, the tilt's fog density
    c: vec4<f32>,
    // Smooth's tilted floor (`tilt.rs`): tan and 1/cos of its angle, the hinge row and the
    // viewer's distance (units). All 0: the flat rotozoomer.
    tilt: vec4<f32>,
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

// The wipe's coverage at picture position `q`: the row's span after n frames
// (spec §4.2), box-filtered over one output pixel. Above and below the
// picture the nearest row's span stands in; the picture is black there.
fn wipe(q: vec2<f32>) -> f32 {
    let b = clamp(i32(floor(q.y)), 0, 199);
    let f0 = f32(170 * 64 + (100 - b) * 50) / 64.0;
    let a1 = f32((19 + b / 5 + 4) & ~7) / 64.0;
    let a2 = f32((-(19 + (199 - b) / 5 + 4)) & ~7) / 64.0;
    let last = 6.0 * u.s.a.y - 1.0;
    let start = f0 + last * a2;
    let end = f0 + last * a1 + 1.0;
    let p = u.misc.z;
    return clamp((min(end, q.x + 0.5 * p) - max(start, q.x - 0.5 * p)) / p, 0.0, 1.0);
}

const FACE_SIZE: vec2<f32> = vec2<f32>(320.0, 200.0);

// The level of detail to give picture_pixels where the map's footprint varies across the screen
// (the ball's rim, the tilted floor). `fw` is the footprint in source pixels and `lod` the view's
// level, in the texture's own levels. For a picture at its own size it is picture_pixels_lod. For
// replacement art (the face's art, and `rotpic` built from it) the footprint is measured in the
// art's own texels, so the level rises with it as the picture's does, and never falls below
// `lod`.
fn level_for(t: texture_2d<f32>, fw: vec2<f32>, lod: f32, size: vec2<f32>) -> f32 {
    let k = picture_art_scale(t, size);
    if (all(k == vec2<f32>(1.0))) {
        return picture_pixels_lod(t, fw, lod, size);
    }
    let texels = fw * k;
    return max(lod, log2(max(max(texels.x, texels.y), PICTURE_MIN_FOOTPRINT)));
}

// The face at picture position `q`, revealed by the wipe: the picture's own
// pixels, sharp, for an output pixel's footprint `fw` (picture pixels) at
// level of detail `lod` (replacement art: filtered). The picture is whole,
// with its own black border (review round 3): nothing of the painted area
// (x 47–282, y 6–189) is extended over it. Beyond the picture the frame is
// the same black, the picture's background: its outermost rows and columns
// are index 0, and the sampler clamps to them.
fn face(q: vec2<f32>, fw: vec2<f32>, lod: f32) -> vec3<f32> {
    let mask = wipe(q);
    if (mask <= 0.0) {
        return vec3<f32>(0.0);
    }
    return mask * picture_pixels(picture, picture_sampler, q / FACE_SIZE, fw, lod, FACE_SIZE).rgb;
}

// What the ball shows at one reference position.
struct Through {
    // The face position seen through the ball (picture pixels).
    q: vec2<f32>,
    // The radius used for the optics (clamped inside the rim), the height of
    // the sphere there, and its normal.
    rc: f32,
    h: f32,
    n: vec3<f32>,
};

// The optics of the ball (spec §4.3) at reference position `r`. Outside the
// ball the position is clamped to the rim, so the result is continuous across
// the screen: `lens` takes its screen derivatives. No early return and no
// branch on the fragment here.
fn lens_at(r: vec2<f32>) -> Through {
    let centre = u.s.b.xy;
    let d = r - centre;
    let rho = length(d);
    // Inside the rim for the optics: the AA band uses the rim's values.
    let rc = min(rho, RADIUS - 1e-3);
    let dir = select(vec2<f32>(1.0, 0.0), d / max(rho, 1e-6), rho > 1e-6);
    let dd = dir * rc;
    let h = sqrt(RADIUS * RADIUS - rc * rc);
    let entry = vec3<f32>(dd, h);
    let n = entry / RADIUS;
    let inside = refract(vec3<f32>(0.0, 0.0, -1.0), n, 1.0 / IOR);
    let exit = entry - 2.0 * dot(entry, inside) * inside;
    let leave = refract(inside, -exit / RADIUS, IOR);
    let hit = exit + leave * ((-RADIUS - exit.z) / leave.z);
    let at = centre + hit.xy;
    return Through(vec2<f32>(at.x, at.y / ROW), rc, h, n);
}

// The glass ball over the face (spec §4.3), `r` in units. The face under
// the ball is sampled only where the ball does not cover it fully.
fn lens(r: vec2<f32>) -> vec3<f32> {
    let p = u.misc.z;
    let direct = vec2<f32>(r.x, r.y / ROW);
    let fw_direct = vec2<f32>(p, p / ROW);
    // The refracted position and its footprint, for every fragment and before
    // any branch on the fragment (the derivatives need uniform control flow).
    // Where the ball's map minifies (its rim) the level rises with the
    // footprint, so the rim is the mip-mapped picture, not unfiltered texels.
    let through = lens_at(r);
    let fw_through = picture_footprint(through.q);
    let lod_through = level_for(picture, fw_through, u.s.b.w, FACE_SIZE);
    let rho = length(r - u.s.b.xy);
    let cover = clamp((RADIUS - rho) / p + 0.5, 0.0, 1.0) * u.s.b.z;
    if (cover <= 0.0) {
        return face(direct, fw_direct, u.s.b.w);
    }
    let seen = face(through.q, fw_through, lod_through);
    // The original's tint arithmetic, in display units.
    let shown = encode6(seen);
    let rim = smoothstep(0.65, 0.98, through.rc / RADIUS);
    let ndh = max(0.0, dot(through.n, normalize(SPOT)));
    let tint = T1 + (T2 - T1) * rim + (T3 - T1) * pow(ndh, 60.0);
    let g = min(vec3<f32>(63.0), shown + tint) - shown * (1.0 - u.s.a.w);
    // The added light: a glint and a Fresnel rim (Schlick).
    let f0 = pow((IOR - 1.0) / (IOR + 1.0), 2.0);
    let fresnel = f0 + (1.0 - f0) * pow(1.0 - through.h / RADIUS, 5.0);
    let glass = decode6(g) + 0.8 * pow(ndh, 400.0) + 0.25 * fresnel * RIM_LIGHT;
    if (cover >= 1.0) {
        return glass;
    }
    return mix(face(direct, fw_direct, u.s.b.w), glass, cover);
}

// The rotozoomer (spec §4.5) at reference position (px, py): `rotpic`'s own
// pixels, sharp while magnified; `rotpic` built from replacement art is
// filtered, at the level `pass.rs` gives in its own texels.
fn rotozoom(px: f32, py: f32) -> vec3<f32> {
    let k = u.s.rot;
    let row = (py + 1.0) / 2.0;
    let col = (px + 1.0) / 2.0;
    let uu = k.x + row * k.z * ASPECT / 1024.0 + col * k.w / 1024.0;
    let vv = k.y + row * k.w * ASPECT / 1024.0 - col * k.z / 1024.0;
    let t = vec2<f32>(uu, vv);
    // Wrapped by hand only to keep the numbers small: the sampler repeats.
    let wrapped = t - 256.0 * floor(t / 256.0);
    // The footprint of the affine map, analytic: per output pixel in x the
    // texel position moves (p/2)·(k.w, -k.z)/1024, in y (p/2)·q·(k.z, k.w)/1024.
    let p = u.misc.z;
    let q = ASPECT / ROW;
    let fw = (p / 2048.0)
        * vec2<f32>(length(vec2<f32>(k.w, k.z * q)), length(vec2<f32>(k.z, k.w * q)));
    let size = vec2<f32>(256.0);
    let c = encode6(picture_pixels(rotpic, rotpic_sampler, wrapped / 256.0, fw, u.s.c.z, size).rgb);
    let flashed = min(vec3<f32>(63.0), c + u.s.c.x);
    let a = u.s.c.y;
    return decode6(flashed * (63.0 - a) / 63.0 + a);
}

// The deepest the tilted plane goes, in multiples of the hinge's depth (`tilt::Z_MAX`).
const TILT_Z_MAX: f32 = 64.0;

// Smooth's tilted floor (review round 4's `lnszoom-tilt` experiment, the default since review
// round 5; `tilt.rs`): the rotozoomer's plane tilted
// about the hinge row into a floor that recedes to a horizon, at reference position `r`
// (units). The point it lands on maps as the flat rotozoomer's does. The texel position is
// continuous across the screen (unwrapped, its depth clamped, no branch on the fragment), so its
// hardware derivatives give `picture_pixels` the footprint, and the level rises with it toward
// the horizon, as the lens does. Fogged to black with depth; above the horizon black, through a
// coverage ramp one output pixel tall.
fn rotozoom_tilt(r: vec2<f32>) -> vec3<f32> {
    let tl = u.s.tilt;
    let hinge = vec2<f32>(160.0, tl.z);
    let d = r - hinge;
    let w = tl.w + d.y * tl.x;
    let z = tl.w / max(w, tl.w / TILT_Z_MAX);
    let p = hinge + z * vec2<f32>(d.x, d.y * tl.y);
    let k = u.s.rot;
    let row = (p.y / ROW + 1.0) / 2.0;
    let col = (p.x + 1.0) / 2.0;
    let uu = k.x + row * k.z * ASPECT / 1024.0 + col * k.w / 1024.0;
    let vv = k.y + row * k.w * ASPECT / 1024.0 - col * k.z / 1024.0;
    let t = vec2<f32>(uu, vv);
    let size = vec2<f32>(256.0);
    let fw = picture_footprint(t);
    let lod = level_for(rotpic, fw, 0.0, size);
    let wrapped = t - 256.0 * floor(t / 256.0);
    let cover = clamp(w / (tl.x * u.misc.z) + 0.5, 0.0, 1.0);
    let light = cover * exp(-u.s.c.w * max(z - 1.0, 0.0));
    let lit = light * picture_pixels(rotpic, rotpic_sampler, wrapped / 256.0, fw, lod, size).rgb;
    let c = encode6(lit);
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
    } else if (phase == 2u && u.s.tilt.x > 0.0) {
        c = rotozoom_tilt(r);
    } else if (phase == 2u) {
        c = rotozoom(r.x, r.y / ROW);
    } else if (phase == 3u) {
        c = vec3<f32>(1.0);
    }
    return vec4<f32>(c, 1.0);
}

// The PLZPART cube (spec §4 "The cube"): six quads in camera space,
// projected with a symmetric frustum, textured per pixel in the port's
// texture space (x 64–190, y 4–60) through perspective-correct UVs.
//
// `cube.rs` documents the texture, the ripple and the projection; its
// `classic_texel` is this shader's integer path.

struct Params {
    // Camera-space corners, face-major (face f's corners at 4f..4f+3).
    verts: array<vec4<f32>, 24>,
    // x: the face's band (0–2); y: its shade s (0–64).
    faces: array<vec4<f32>, 6>,
    // Each corner's texture point (xy).
    uv: array<vec4<f32>, 4>,
    // x: 1/tan_x; y: 1/tan_y; z: near; w: far.
    proj: vec4<f32>,
    // x: the ripple's row offset dd; y: 1 = classic.
    misc: vec4<f32>,
};

@group(0) @binding(0) var<uniform> params: Params;
// The three 64-entry bands, display (sRGB-encoded) values 0–1 (w unused).
@group(0) @binding(1) var<storage, read> bands: array<vec4<f32>, 192>;
// `initvect`'s integer `sini`, one period (Classic).
@group(0) @binding(2) var<storage, read> sini_table: array<i32, 512>;

const TAU: f32 = 6.283185307179586;

// sRGB-encoded display value to linear.
fn decode(s: vec3<f32>) -> vec3<f32> {
    let low = s / 12.92;
    let high = pow((s + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4));
    return select(high, low, s <= vec3<f32>(0.04045));
}

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) face: u32,
};

@vertex
fn vs(@builtin(vertex_index) i: u32) -> VsOut {
    var order = array<u32, 6>(0u, 1u, 2u, 0u, 2u, 3u);
    let face = i / 6u;
    let corner = order[i % 6u];
    let p = params.verts[face * 4u + corner].xyz;
    let near = params.proj.z;
    let far = params.proj.w;
    var out: VsOut;
    // Screen y grows downward with the port's y, so clip y is −y.
    out.pos = vec4<f32>(
        p.x * params.proj.x,
        -p.y * params.proj.y,
        (p.z - near) * far / (far - near),
        p.z,
    );
    out.uv = params.uv[corner].xy;
    out.face = face;
    return out;
}

fn sini_i(i: i32) -> i32 {
    return sini_table[u32(i & 511)];
}

// `sini` continuous (Smooth): 127 sin(2πa/512), the turn taken mod 1 first.
fn sini_f(a: f32) -> f32 {
    return 127.0 * sin(TAU * fract(a / 512.0));
}

// The port's texel with its ripple, integer (Classic): `cube.rs` `classic_texel`.
fn texel_int(tx: i32, ty: i32, dd: i32) -> i32 {
    let d = sini_i(8 * (ty + dd)) / 3;
    let x = tx + d;
    let y = ty + select(0, 1, d < 0);
    return sini_i(4 * y + sini_i(2 * x)) / 4 + 32;
}

// The same, continuous, at a lattice point (Smooth).
fn texel_f(tx: f32, ty: f32, dd: f32) -> f32 {
    let d = sini_f(8.0 * (ty + dd)) / 3.0;
    let x = tx + d;
    let y = ty + select(0.0, 1.0, d < 0.0);
    return sini_f(4.0 * y + sini_f(2.0 * x)) / 4.0 + 32.0;
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let band = u32(params.faces[in.face].x) * 64u;
    if (params.misc.y > 0.5) {
        // Classic: the nearest texel (the port's 16.16 coordinates start at
        // +0.5, so texel n covers [n − 0.5, n + 0.5)) and its band entry.
        let t = floor(in.uv + vec2<f32>(0.5));
        let v = texel_int(i32(t.x), i32(t.y), i32(params.misc.x));
        let i = u32(clamp(v, 0, 63));
        // `shadepal`: `(vga · s) >> 6` on the six-bit DAC value, then decoded.
        let vga = floor(bands[band + i].rgb * 63.0 + vec3<f32>(0.5));
        let shaded = floor(vga * params.faces[in.face].y / 64.0) / 63.0;
        return vec4<f32>(decode(shaded), 1.0);
    }
    // Smooth: the texel field filtered bilinearly between lattice points, and
    // the band interpolated between entries.
    let n = floor(in.uv);
    let f = in.uv - n;
    let dd = params.misc.x;
    let top = mix(texel_f(n.x, n.y, dd), texel_f(n.x + 1.0, n.y, dd), f.x);
    let bottom = mix(texel_f(n.x, n.y + 1.0, dd), texel_f(n.x + 1.0, n.y + 1.0, dd), f.x);
    let shade = params.faces[in.face].y / 64.0;
    let v = clamp(mix(top, bottom, f.y), 0.0, 63.0);
    let i = u32(floor(v));
    let j = min(i + 1u, 63u);
    let rgb = mix(bands[band + i].rgb, bands[band + j].rgb, v - f32(i));
    // The DAC value shaded, then decoded.
    return vec4<f32>(decode(rgb * shade), 1.0);
}

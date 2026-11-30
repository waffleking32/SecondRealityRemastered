//! Golden frames of the MNTSCRL passes (spec §4.8, §5): ticks 12 (the leaves
//! fading in), 200 (the sky and the lettering fading in), 681, 1281 and 1881
//! (the scroll), and 2010 (the fade-out), in both styles, landscape and
//! portrait, rendered through `MntscrlPass` into a 4-sample target as the
//! player and export create it (the passes draw single-sample into the
//! resolved `view`). Smooth's 1281 is at 1281.5, between whole ticks.
//!
//! Also the golden-free checks: black frames, classic's cells against the
//! CPU, smooth's surface target against `Surface::invert`, and the nearer
//! surface winning at a fold.

use std::sync::OnceLock;

use mntscrl::Timeline;
use mntscrl::classic;
use mntscrl::data::{HEIGHT, WIDTH};
use mntscrl::pass::{MntscrlPass, view_transform_centred};
use mntscrl::smooth::{self, LEAF_INDEX};
use mntscrl::surface::{MESH_U_MAX, MESH_U_MIN, V_MAX};
use srr_core::{Framing, Style};
use srr_gpu::{Gpu, SAMPLES, golden, render_to_rgba_samples, require_adapter, srgb};

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];
const STYLES: [(Style, &str); 2] = [(Style::Smooth, "smooth"), (Style::Classic, "classic")];
const TICKS: [i64; 6] = [12, 200, 681, 1281, 1881, 2010];

/// The golden's tick: smooth's 1281 at 1281.5, between whole ticks.
fn golden_tick(tick: i64, style: Style) -> (f64, String) {
    match (tick, style) {
        (1281, Style::Smooth) => (1281.5, "1281.5".into()),
        _ => (tick as f64, tick.to_string()),
    }
}

fn framing(width: u32, height: u32) -> Framing {
    Framing { width, height }
}

/// The timeline, built once: the surface fit and the sky diffusion take a
/// while.
fn timeline() -> &'static Timeline {
    static T: OnceLock<Timeline> = OnceLock::new();
    T.get_or_init(|| Timeline::new().expect("timeline"))
}

struct Rig {
    gpu: Gpu,
    timeline: &'static Timeline,
    pass: MntscrlPass,
}

impl Rig {
    /// The pass as the player builds it: the bundled art in smooth.
    fn new() -> Option<Rig> {
        let gpu = require_adapter()?;
        let timeline = timeline();
        let pass = MntscrlPass::new(&gpu, timeline);
        Some(Rig {
            gpu,
            timeline,
            pass,
        })
    }

    /// The pass with smooth's picture decoded from HILLBACK's indices (the
    /// path without art).
    fn index() -> Option<Rig> {
        let gpu = require_adapter()?;
        let timeline = timeline();
        let pass = MntscrlPass::with_art(&gpu, timeline, None);
        Some(Rig {
            gpu,
            timeline,
            pass,
        })
    }

    /// Swaps in a pass with smooth's picture from `(leaves, sky)`, or decoded
    /// when `None`, on the same device.
    fn use_art(&mut self, art: Option<(&[u8], &[u8])>) {
        self.pass = MntscrlPass::with_art(&self.gpu, self.timeline, art);
    }

    fn render(&mut self, tick: f64, style: Style, w: u32, h: u32) -> Vec<u8> {
        let frame = framing(w, h);
        let state = self.timeline.at(tick, style);
        let (gpu, pass) = (&self.gpu, &mut self.pass);
        render_to_rgba_samples(gpu, w, h, SAMPLES, |enc, target| {
            pass.draw(gpu, enc, target, &state, &frame)
        })
    }
}

/// A 6-bit display value through decode and encode, as the tonemap writes it.
fn byte(v: u8) -> f32 {
    (255.0 * srgb::encode(srgb::decode(f32::from(v) / 63.0))).round()
}

fn pixel(rgba: &[u8], w: u32, x: usize, y: usize) -> [u8; 3] {
    let at = (y * w as usize + x) * 4;
    [rgba[at], rgba[at + 1], rgba[at + 2]]
}

#[test]
fn mntscrl_frames_match_their_goldens() {
    let Some(mut rig) = Rig::new() else { return };
    for tick in TICKS {
        for (style, style_name) in STYLES {
            for (w, h) in SHAPES {
                let (t, name) = golden_tick(tick, style);
                let rgba = rig.render(t, style, w, h);
                golden::check(&format!("mntscrl-{name}-{style_name}-{w}x{h}"), w, h, &rgba);
            }
        }
    }
}

/// Black before the leaves (0, 1), at the end (2043) and past it (2100,
/// clamped), in both styles and shapes.
#[test]
fn black_frames() {
    let Some(mut rig) = Rig::new() else { return };
    for tick in [0.0, 1.0, 2043.0, 2100.0] {
        for (style, _) in STYLES {
            for (w, h) in SHAPES {
                let rgba = rig.render(tick, style, w, h);
                let brightest = rgba.chunks(4).flat_map(|p| p[..3].to_vec()).max();
                assert!(
                    brightest <= Some(1),
                    "{tick} {style:?} {w}x{h}: a channel at {brightest:?}"
                );
            }
        }
    }
}

/// At 4:3 an original pixel is 5 × 6 output pixels; its centre is the CPU
/// classic colour, `palette(T)[index_frame(T)[cell]]`, the closed form the
/// port's dumps hash to.
#[test]
fn classic_cells_equal_the_cpu() {
    let Some(mut rig) = Rig::new() else { return };
    let (w, h) = (1600, 1200);
    for tick in [500i64, 1881] {
        let rgba = rig.render(tick as f64, Style::Classic, w, h);
        let data = &timeline().data;
        let index = classic::index_frame(data, tick);
        let palette = classic::palette(data, tick);
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let want = palette[usize::from(index[y * WIDTH + x])];
                let got = pixel(&rgba, w, 5 * x + 2, 6 * y + 3);
                for c in 0..3 {
                    let b = byte(want[c]);
                    assert!(
                        (f32::from(got[c]) - b).abs() <= 1.0,
                        "tick {tick} cell ({x}, {y}): {got:?}, want 6-bit {want:?} \
                         ({b} in channel {c})"
                    );
                }
            }
        }
    }
}

/// An output pixel's centre at 320×240 (1 unit a pixel), in reference
/// pixels (x, row).
fn reference_pixel(i: usize, j: usize) -> (f64, f64) {
    (i as f64 + 0.5, (j as f64 + 0.5) / 1.2)
}

/// At every covered pixel of the surface target, the (u, v) written is the
/// fitted map's inverse at the pixel's centre, within 0.05, at ≥ 99 % of the
/// covered pixels. (The mesh is the map sampled every 0.5 and interpolated
/// linearly in each triangle; `surface::tests::the_fit_matches_the_lists`
/// checks the cell-hit rate on the CPU.)
#[test]
fn the_surface_pass_matches_the_lists() {
    let Some(mut rig) = Rig::new() else { return };
    let (w, h) = (320usize, 240usize);
    let state = rig.timeline.at(1000.0, Style::Smooth);
    let texels = rig
        .pass
        .surface_texels(&rig.gpu, &state, &framing(w as u32, h as u32));
    let surface = &rig.timeline.surface;
    let (mut covered, mut close, mut worst) = (0usize, 0usize, 0.0f64);
    for j in 0..h {
        for i in 0..w {
            let t = texels[j * w + i];
            if t[3] == 0.0 {
                continue;
            }
            assert_eq!(t[3], 1.0, "pixel ({i}, {j})");
            covered += 1;
            let (gu, gv) = (f64::from(t[0]), f64::from(t[1]));
            let (x, y) = reference_pixel(i, j);
            let (u, v) = surface.invert(x, y, (gu, gv));
            let err = (u - gu).abs().max((v - gv).abs());
            worst = worst.max(err);
            if err <= 0.05 {
                close += 1;
            }
        }
    }
    let share = close as f64 / covered as f64;
    eprintln!(
        "surface: {covered} covered pixels, {:.3} % within 0.05 (worst {worst:.3})",
        100.0 * share
    );
    assert!(covered > 10_000, "{covered} covered pixels");
    assert!(share >= 0.99, "{:.3} % within 0.05", 100.0 * share);
}

/// Every (u, v) in the mesh's domain that the fitted map takes to (x, y),
/// by Newton from a grid of starts around `near`.
fn preimages(rig: &Rig, (x, y): (f64, f64), near: (f64, f64)) -> Vec<(f64, f64)> {
    let surface = &rig.timeline.surface;
    let mut out: Vec<(f64, f64)> = Vec::new();
    for du in -24..=24 {
        for dv in -8..=8 {
            let start = (near.0 + f64::from(du) * 0.5, near.1 + f64::from(dv) * 0.5);
            let (u, v) = surface.invert(x, y, start);
            let (fx, fy) = surface.map(u, v);
            let inside = (MESH_U_MIN..=MESH_U_MAX).contains(&u) && (0.0..=V_MAX).contains(&v);
            if inside
                && (fx - x).hypot(fy - y) < 1e-6
                && out.iter().all(|&(a, b)| (a - u).hypot(b - v) > 0.05)
            {
                out.push((u, v));
            }
        }
    }
    out
}

/// At the folds over sky (`Surface::folds`, u ∈ [119, 237], where the
/// picture is not leaves), the surface overlaps itself: where an output
/// pixel's centre has several preimages on the mesh, the target holds the
/// one with the smallest u.
#[test]
fn the_nearer_surface_wins() {
    let Some(mut rig) = Rig::new() else { return };
    let (w, h) = (320usize, 240usize);
    let state = rig.timeline.at(1000.0, Style::Smooth);
    let texels = rig
        .pass
        .surface_texels(&rig.gpu, &state, &framing(w as u32, h as u32));
    let folds = rig.timeline.surface.folds();
    let mut seen = std::collections::HashSet::new();
    let (mut checked, mut nearer) = (0usize, 0usize);
    for &(fu, fv) in folds.iter().filter(|&&(u, _)| u >= 119.0) {
        let (x, y) = rig.timeline.surface.map(fu, fv);
        let (i, j) = (x.floor() as i64, (y * 1.2).floor() as i64);
        if !(0..w as i64).contains(&i) || !(0..h as i64).contains(&j) {
            continue;
        }
        let (i, j) = (i as usize, j as usize);
        let (px, py) = reference_pixel(i, j);
        let cell = py.floor() as usize * WIDTH + px.floor() as usize;
        if rig.timeline.data.bg[cell] >= LEAF_INDEX || !seen.insert((i, j)) {
            continue;
        }
        let mut pre = preimages(&rig, (px, py), (fu, fv));
        if pre.len() < 2 {
            continue;
        }
        pre.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Only where the sheets are well apart, so the mesh's linear
        // interpolation cannot blur which one is drawn.
        if pre[1].0 - pre[0].0 < 0.5 {
            continue;
        }
        let t = texels[j * w + i];
        assert_eq!(t[3], 1.0, "fold pixel ({i}, {j}) is covered");
        checked += 1;
        let gu = f64::from(t[0]);
        let best = pre
            .iter()
            .map(|p| (p.0 - gu).abs())
            .enumerate()
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .expect("two preimages");
        if best.0 == 0 {
            nearer += 1;
        } else {
            eprintln!("pixel ({i}, {j}): drawn u {gu:.3}, preimages {pre:?}");
        }
    }
    eprintln!("folds over sky: {checked} pixels with two sheets, {nearer} drew the nearer");
    assert!(checked >= 5, "only {checked} fold pixels found");
    assert_eq!(nearer, checked);
}

/// Sharp pixels (sharp-pixels spec §4.8): before the lettering (τ < 136), at
/// 1500×1125 (4.6875 px a column, 5.625 a row), every output pixel whose
/// footprint lies inside one HILLBACK pixel is that pixel's colour in the
/// tick's smooth picture palette. Tick 12 is the leaves fading in; at 130
/// they are at full contrast.
#[test]
fn the_smooth_picture_is_its_pixels() {
    let Some(mut rig) = Rig::index() else { return };
    let (w, h) = (1500u32, 1125u32);
    let k = view_transform_centred(&framing(w, h)).map(f64::from);
    // The whole output is the 4:3 frame: the extension's blur and darkening
    // cannot enter.
    assert_eq!((k[2], k[3]), (0.0, 0.0));
    assert!(
        (k[0] * f64::from(w) - 320.0).abs() < 1e-3 && (k[1] * f64::from(h) - 240.0).abs() < 1e-3
    );
    let (fx, fy) = (k[0], k[1] / 1.2);
    let interior = |s: f64, f: f64| {
        let fr = s - s.floor();
        fr >= f / 2.0 + 0.02 && fr <= 1.0 - f / 2.0 - 0.02
    };
    for tick in [12.0, 130.0] {
        let state = rig.timeline.at(tick, Style::Smooth);
        assert!(!state.text_on, "tick {tick}: the lettering is off");
        assert_eq!(state.palette, smooth::palette(&rig.timeline.data, tick));
        let rgba = rig.render(tick, Style::Smooth, w, h);
        // Smooth's picture indices and palette: HILLBACK's, the fringe faded
        // with the sky.
        assert_eq!(
            state.picture_palette,
            smooth::picture_palette(&rig.timeline.data, tick)
        );
        let bg = smooth::picture_index(&rig.timeline.data);
        let (mut area, mut checked) = (0usize, 0usize);
        for py in 0..h as usize {
            for px in 0..w as usize {
                let sx = (px as f64 + 0.5) * k[0] + k[2];
                let sy = ((py as f64 + 0.5) * k[1] + k[3]) / 1.2;
                assert!((0.0..320.0).contains(&sx) && (0.0..200.0).contains(&sy));
                area += 1;
                if !interior(sx, fx) || !interior(sy, fy) {
                    continue;
                }
                checked += 1;
                let want =
                    state.picture_palette[usize::from(bg[sy as usize * WIDTH + sx as usize])];
                let got = pixel(&rgba, w, px, py);
                for c in 0..3 {
                    let b = (255.0 * srgb::encode(srgb::decode(want[c] / 63.0))).round();
                    assert!(
                        (f32::from(got[c]) - b).abs() <= 2.0,
                        "tick {tick} ({px}, {py}) source ({sx:.3}, {sy:.3}): {got:?}, want {b} in {c}"
                    );
                }
            }
        }
        assert!(checked * 10 >= area, "{checked} interior of {area}");
    }
}

/// No blue fringe shows before the sky fades in. HILLBACK's leaf edges are painted in blue leaf-range
/// entries (the leaves blended into the sky by hand), which fade in with the
/// leaves from tick 2 while the sky stays black to 137. At 4:3, 1500×1125,
/// every output pixel whose footprint holds a blue leaf texel next to the sky
/// may show no more blue than the leaf texels of its footprint that are not
/// blue, or the brightest blue the sky shows at that tick: none at 100, the
/// sky's own level mid-fade at 150 and 170. With the bundled art the fringe is transparent, but the art is filtered and its edges
/// are xBRZ's, so a pixel shows leaf colour from beyond its own texels and the
/// rule above does not apply (measured: 3,056 of 33,047 edge pixels at 100,
/// all green leaf). There no edge pixel may be bluer than its own red and
/// green by more than 8 codes beyond the sky's blue (measured 6, where an
/// interior blue leaf pixel's filtered colour reaches the edge; a blue fringe
/// is far bluer).
#[test]
fn leaf_edges_show_only_the_leaf_and_the_visible_sky() {
    let Some(mut rig) = Rig::index() else { return };
    leaf_edges(&mut rig);
    // The bundled art: the fringe is transparent there.
    let Some(mut rig) = Rig::new() else { return };
    leaf_edges(&mut rig);
}

fn leaf_edges(rig: &mut Rig) {
    let (w, h) = (1500u32, 1125u32);
    let k = view_transform_centred(&framing(w, h)).map(f64::from);
    assert_eq!((k[2], k[3]), (0.0, 0.0));
    let (fx, fy) = (k[0], k[1] / 1.2);
    let data = &timeline().data;
    let bg = &data.bg;
    let (wi, hi) = (WIDTH as i64, HEIGHT as i64);
    let blue = |e: u8| smooth::is_blue_leaf(data, e);
    let sky = |x: i64, y: i64| bg[(y * wi + x) as usize] < LEAF_INDEX;
    let at_sky = |x: i64, y: i64| {
        (-1..=1).any(|dy| {
            (-1..=1).any(|dx| {
                let (xx, yy) = (x + dx, y + dy);
                (0..wi).contains(&xx) && (0..hi).contains(&yy) && sky(xx, yy)
            })
        })
    };
    for tick in [100.0, 150.0, 170.0] {
        let palette = smooth::palette(data, tick);
        let sky_blue = (0..usize::from(LEAF_INDEX))
            .map(|e| palette[e][2])
            .fold(0.0f32, f32::max);
        let code = |v: f32| (255.0 * srgb::encode(srgb::decode(v / 63.0))).round();
        let rgba = rig.render(tick, Style::Smooth, w, h);
        let (mut edges, mut worst, mut overs) = (0usize, (f32::MIN, 0usize, 0usize), 0usize);
        let mut bluish = f32::MIN;
        for py in 0..h as usize {
            for px in 0..w as usize {
                let sx = (px as f64 + 0.5) * k[0] + k[2];
                let sy = ((py as f64 + 0.5) * k[1] + k[3]) / 1.2;
                let x0 = ((sx - fx / 2.0).floor() as i64).clamp(0, wi - 1);
                let x1 = ((sx + fx / 2.0).floor() as i64).clamp(0, wi - 1);
                let y0 = ((sy - fy / 2.0).floor() as i64).clamp(0, hi - 1);
                let y1 = ((sy + fy / 2.0).floor() as i64).clamp(0, hi - 1);
                let mut fringe = false;
                let mut bound = sky_blue;
                for y in y0..=y1 {
                    for x in x0..=x1 {
                        let e = bg[(y * wi + x) as usize];
                        if blue(e) {
                            fringe |= at_sky(x, y);
                        } else if e >= LEAF_INDEX {
                            bound = bound.max(palette[usize::from(e)][2]);
                        }
                    }
                }
                if !fringe {
                    continue;
                }
                edges += 1;
                let got = pixel(&rgba, w, px, py);
                let over = f32::from(got[2]) - code(bound);
                let bluer = f32::from(got[2]) - f32::from(got[0].max(got[1])) - code(sky_blue);
                overs += usize::from(over > 2.0);
                bluish = bluish.max(bluer);
                if over > worst.0 {
                    worst = (over, px, py);
                }
            }
        }
        assert!(edges > 10_000, "tick {tick}: {edges} edge pixels");
        eprintln!(
            "art {}, tick {tick}: {overs} of {edges} edge pixels bluer than their texels, \
             worst {:?}; blue over red and green and the sky {bluish}",
            rig.pass.has_art(),
            worst
        );
        if rig.pass.has_art() {
            assert!(
                bluish <= 8.0,
                "art, tick {tick}: an edge pixel is {bluish} codes bluer than its red and green \
                 beyond the sky"
            );
        } else {
            assert!(
                worst.0 <= 2.0,
                "tick {tick}: ({}, {}) shows {} codes more blue than the leaf or the sky",
                worst.1,
                worst.2,
                worst.0
            );
        }
    }
}

/// Without art, the enhancer runs at construction (the tick-0 palette), then
/// only when smooth's picture palette changes; classic draws never run it. With art
/// it never runs.
#[test]
fn the_enhancer_reruns_only_on_palette_change() {
    let Some(mut rig) = Rig::index() else { return };
    assert_eq!(rig.pass.runs(), 1, "new runs once");
    let mut last = rig.timeline.at(0.0, Style::Smooth).picture_palette;
    let mut expected = 1;
    for tick in [300.0, 400.0, 100.0] {
        let palette = rig.timeline.at(tick, Style::Smooth).picture_palette;
        if palette != last {
            expected += 1;
        }
        last = palette;
        rig.render(tick, Style::Smooth, 320, 180);
        assert_eq!(rig.pass.runs(), expected, "smooth {tick}");
    }
    // 300 and 400 are inside the constant ramp: the second run is skipped.
    assert_eq!(
        rig.timeline.at(300.0, Style::Smooth).picture_palette,
        rig.timeline.at(400.0, Style::Smooth).picture_palette
    );
    assert_eq!(expected, 3);
    rig.render(1500.0, Style::Classic, 320, 180);
    assert_eq!(rig.pass.runs(), expected, "classic does not run it");
    let Some(mut rig) = Rig::new() else { return };
    assert!(rig.pass.has_art(), "the bundled art");
    for tick in [0.0, 100.0, 300.0, 2000.0] {
        rig.render(tick, Style::Smooth, 320, 180);
    }
    assert_eq!(rig.pass.runs(), 0, "with art");
}

/// A classic draw between two smooth draws of one tick leaves the second
/// smooth frame unchanged.
#[test]
fn a_classic_draw_between_smooth_draws_changes_nothing() {
    let Some(mut rig) = Rig::new() else { return };
    for art in [true, false] {
        if !art {
            rig.use_art(None);
        }
        let before = rig.render(900.0, Style::Smooth, 320, 180);
        rig.render(1500.0, Style::Classic, 320, 180);
        let after = rig.render(900.0, Style::Smooth, 320, 180);
        assert!(before == after, "art {art}");
    }
}

/// `rgba` (`w`×`h`) box-reduced by `kx`×`ky` blocks, in 8-bit display units.
fn reduce(rgba: &[u8], w: u32, h: u32, kx: u32, ky: u32) -> Vec<u8> {
    let (rw, rh) = (w / kx, h / ky);
    let mut out = Vec::with_capacity((rw * rh * 4) as usize);
    for y in 0..rh {
        for x in 0..rw {
            let mut sum = [0u32; 4];
            for dy in 0..ky {
                for dx in 0..kx {
                    let at = (((y * ky + dy) * w + x * kx + dx) * 4) as usize;
                    for (c, v) in sum.iter_mut().enumerate() {
                        *v += u32::from(rgba[at + c]);
                    }
                }
            }
            out.extend(sum.map(|v| (v as f32 / (kx * ky) as f32).round() as u8));
        }
    }
    out
}

/// The share of pixels of `a` and `b` (RGBA) differing by more than `tol` in
/// any channel, and the largest difference, over the pixels `keep` allows.
fn differ(a: &[u8], b: &[u8], tol: u8, keep: impl Fn(usize) -> bool) -> (f64, u8) {
    let (mut n, mut all, mut worst) = (0usize, 0usize, 0u8);
    for (i, (p, q)) in a.chunks(4).zip(b.chunks(4)).enumerate() {
        if !keep(i) {
            continue;
        }
        let d = (0..3).map(|k| p[k].abs_diff(q[k])).max().unwrap();
        worst = worst.max(d);
        n += usize::from(d > tol);
        all += 1;
    }
    (n as f64 / all as f64, worst)
}

/// Ticks through the leaves' fade-in (from 1), the opening before the sky,
/// the sky's fade-in (from 137, half speed), the hold, the cue (1979) and the
/// fade-out to black (2043).
const FADE_TICKS: [f64; 18] = [
    0.5, 1.5, 6.0, 12.0, 40.0, 100.0, 136.5, 140.0, 150.0, 170.0, 200.0, 263.5, 681.0, 1978.5,
    1979.0, 1995.0, 2020.0, 2043.0,
];

/// The art path draws the index path's picture and fades.
/// Art that is the picture itself (the leaves layer: each leaf pixel but the
/// fringe, opaque; the sky layer: each sky pixel and, at a fringe pixel, that
/// pixel's own colour, so it fades with the sky as the index path's fringe
/// entries do; both enlarged 4x by nearest neighbour) is rendered against the
/// decoded picture at 4:3 1600×1200 (a picture pixel is 5×6 output pixels)
/// through the leaves' fade-in, the opening, the sky's fade-in, the hold and
/// the fade-out, and both are reduced to 1x (one block per picture pixel).
///
/// - Interior pixels (the pixel and its 8 neighbours all sky, or all leaf and
///   no fringe): at most 0.25 % differ by more than 3/255, none by more than
///   12 (measured on Dozen ≤ 0.15 %, worst 10). This is the fade timing: the
///   sky black to 137 then rising at half speed, the leaves from 1, the
///   fade-out from 1979. The rest is the art being filtered (de-ringed
///   Catmull-Rom on its texels, then faded) where the index path draws sharp
///   pixels each already faded: a few textured leaf blocks mid-fade.
/// - Edge pixels before the lettering (τ < 136): none differ by more than 16
///   (measured worst 10). From 136 on they differ by design where the
///   lettering meets the leaves: the fringe is no longer leaf, so letters pass
///   behind the leaf's own edge, and the leaf coverage there is the filtered
///   alpha rather than a sharp mask (measured up to 26 % of edge blocks, worst
///   230, the letters' lilac over a former fringe pixel).
#[test]
fn the_art_path_is_the_index_path() {
    let Some(mut rig) = Rig::index() else { return };
    let (w, h) = (1600u32, 1200u32);
    let index: Vec<Vec<u8>> = FADE_TICKS
        .iter()
        .map(|&t| rig.render(t, Style::Smooth, w, h))
        .collect();
    let data = &timeline().data;
    let fringe = smooth::fringe(data);
    let leaves = mntscrl::art::leaves(data);
    let mut sky: Vec<[u8; 4]> = mntscrl::art::sky(data)
        .into_iter()
        .map(|[r, g, b]| [r, g, b, 255])
        .collect();
    for (p, &f) in fringe.iter().enumerate() {
        if f {
            let [r, g, b] =
                data.pal[usize::from(data.bg[p])].map(|c| mntscrl::art::to8(f32::from(c)));
            sky[p] = [r, g, b, 255];
        }
    }
    let (pw, ph) = (WIDTH as u32, HEIGHT as u32);
    let leaves = srr_picture::art::nearest_png(pw, ph, &leaves, 4);
    let sky = srr_picture::art::nearest_png(pw, ph, &sky, 4);
    rig.use_art(Some((&leaves, &sky)));
    // Interior picture pixels: the pixel and its 8 neighbours all sky, or all
    // leaf and none of them fringe. There both paths draw the same flat
    // colour under the same lettering weight, so only the fades can differ.
    let group = |p: usize| match (data.bg[p] < LEAF_INDEX, fringe[p]) {
        (true, _) => 0,
        (false, false) => 1,
        (false, true) => 2,
    };
    let interior = |p: usize| {
        let (x, y) = ((p % WIDTH) as i64, (p / WIDTH) as i64);
        let g = group(p);
        g != 2
            && (-1..=1).all(|dy| {
                (-1..=1).all(|dx| {
                    let (xx, yy) = (x + dx, y + dy);
                    !((0..WIDTH as i64).contains(&xx) && (0..HEIGHT as i64).contains(&yy))
                        || group((yy * WIDTH as i64 + xx) as usize) == g
                })
            })
    };
    let kept = (0..WIDTH * HEIGHT).filter(|&p| interior(p)).count();
    eprintln!("{kept} of {} picture pixels are interior", WIDTH * HEIGHT);
    assert!(kept > 30_000, "{kept}");
    for (&t, index) in FADE_TICKS.iter().zip(&index) {
        let art = rig.render(t, Style::Smooth, w, h);
        let (index1, art1) = (reduce(index, w, h, 5, 6), reduce(&art, w, h, 5, 6));
        let (inner, inner_worst) = differ(&index1, &art1, 3, interior);
        let (edge, edge_worst) = differ(&index1, &art1, 3, |p| !interior(p));
        eprintln!(
            "tick {t}: at 1x, interior {:.4} % off by more than 3, worst {inner_worst}; \
             edges {:.4} %, worst {edge_worst}",
            100.0 * inner,
            100.0 * edge
        );
        assert!(
            inner <= 0.0025 && inner_worst <= 12,
            "tick {t}: interior {inner}, worst {inner_worst}"
        );
        if t < 136.0 {
            assert!(edge_worst <= 16, "tick {t}: edges worst {edge_worst}");
        }
    }
}

/// The luminance of pixel (x, y), 8-bit display units (Rec. 709 weights on
/// the encoded values: a measure of the step the eye sees).
fn luma(rgba: &[u8], w: u32, x: usize, y: usize) -> f32 {
    let [r, g, b] = pixel(rgba, w, x, y);
    0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b)
}

/// The portrait ticks: the opening (leaves only), the sky fading in, the
/// scroll with the lettering high in the frame and leaving it upward, the
/// hold, and the fade-out.
const PORTRAIT_TICKS: [f64; 6] = [100.0, 300.0, 681.0, 1281.5, 1881.0, 2010.0];

/// Both smooth picture paths: the bundled art, then the decoded indices.
fn both_paths(mut check: impl FnMut(&mut Rig, &str)) {
    let Some(mut rig) = Rig::new() else { return };
    assert!(rig.pass.has_art(), "the bundled art is present");
    check(&mut rig, "art");
    rig.use_art(None);
    check(&mut rig, "index");
}

/// At 9:16 smooth's 4:3 frame stands on the bottom of the
/// screen at full width. At 360×640 the bottom 270 rows are the 360×270 (4:3)
/// frame, pixel for pixel within the golden tolerance: the picture's bottom
/// row is the screen's bottom row, and there is no mirrored copy below it.
#[test]
fn smooth_portrait_frame_stands_on_the_bottom() {
    both_paths(|rig, path| {
        let (w, h, fh) = (360u32, 640u32, 270u32);
        for t in PORTRAIT_TICKS {
            let tall = rig.render(t, Style::Smooth, w, h);
            let frame = rig.render(t, Style::Smooth, w, fh);
            let bottom = &tall[((h - fh) * w * 4) as usize..];
            let (share, worst) = differ(bottom, &frame, 3, |_| true);
            eprintln!(
                "{path} tick {t}: bottom {fh} rows vs 4:3, {:.4} % off by more than 3, worst {worst}",
                100.0 * share
            );
            assert!(share <= 0.005, "{path} tick {t}: {share}");
        }
    });
}

/// Above the frame the night sky goes on. At 1080×1920 (9:16)
/// and 1080×1440 (3:4), the frame's top edge 810 rows above the bottom, over
/// the columns left of
/// the top-right tree (x < 270 units):
///
/// - the join leaves no seam: the luminance step across the frame's top
///   edge is at most 1.5 (8-bit units) on average and at most 4 at 95 % of
///   the columns;
/// - the sky darkens upward monotonically: the median luminance of each row
///   from the edge to the top never rises, and the top row's is below the
///   edge's where the sky is lit.
#[test]
fn smooth_portrait_sky_continues_and_darkens() {
    both_paths(|rig, path| {
        let w = 1080u32;
        let cols = (270.0 * 3.375) as usize;
        for (h, t) in [1920u32, 1440]
            .into_iter()
            .flat_map(|h| PORTRAIT_TICKS.map(|t| (h, t)))
        {
            let edge = (h - 810) as usize;
            let rgba = rig.render(t, Style::Smooth, w, h);
            let mut steps: Vec<f32> = (0..cols)
                .map(|x| (luma(&rgba, w, x, edge) - luma(&rgba, w, x, edge - 1)).abs())
                .collect();
            steps.sort_by(f32::total_cmp);
            let mean = steps.iter().sum::<f32>() / steps.len() as f32;
            let p95 = steps[steps.len() * 95 / 100];
            let median = |y: usize| {
                let mut v: Vec<f32> = (0..cols).map(|x| luma(&rgba, w, x, y)).collect();
                v.sort_by(f32::total_cmp);
                v[v.len() / 2]
            };
            let (mut last, mut rises) = (median(edge - 1), Vec::new());
            for y in (0..edge - 1).rev() {
                let m = median(y);
                if m > last {
                    rises.push((y, last, m));
                }
                last = m;
            }
            let (at_edge, at_top) = (median(edge), median(0));
            eprintln!(
                "{path} {w}x{h} tick {t}: join step mean {mean:.3}, 95th {p95:.3}; \
                 median luma at the edge {at_edge:.2}, at the top {at_top:.2}; rises {rises:?}"
            );
            assert!(mean <= 1.5 && p95 <= 4.0, "{path} tick {t}: {mean} {p95}");
            assert!(rises.is_empty(), "{path} tick {t}: rises {rises:?}");
            if at_edge >= 4.0 {
                assert!(at_top < at_edge, "{path} tick {t}: {at_top} {at_edge}");
            }
        }
    });
}

//! Classic outside the frame (spec §4.6, ruling candidate RS6): the
//! reference grid continued past 320×200 with the scene model, one sample a
//! cell. Inside the frame a cell is the original's (`pixel_map`, `bg`);
//! outside, the model's background dithered between two of the picture's
//! own palette entries in the picture's checker (ruling RS-M1: flat
//! quantisation showed a seam against the dithered picture), and the strip
//! cell its ray reaches as the maps were traced (with the reflections' fog
//! shift, map 0's timing).
//!
//! Not adapted from the port: the port has no margins.

use std::sync::OnceLock;

use srr_core::Framing;

use crate::data::{Data, HEIGHT, NO_LIST, WIDTH, WINDOW_COLUMNS};
use crate::scene::{CAM_L, camera_ray, shade, strip_path};
use crate::strip::{col_plus, fog_k, row};

/// The reference frame in units (a row is 1.2 units): 320 × 240.
pub const REF_W: f64 = 320.0;
pub const REF_H: f64 = 240.0;
/// Units a reference row.
pub const ROW_UNITS: f64 = 1.2;
/// The extent is rounded outward to multiples of 16 cells.
pub const CELL_STEP: i32 = 16;
/// The output aspect is clamped to 1:4..4:1; outside it the edge cells
/// repeat.
pub const MIN_ASPECT: f64 = 0.25;
pub const MAX_ASPECT: f64 = 4.0;
/// The strip is defined for a ≤ 100 only (spec §4.5).
pub const STRIP_A_MAX: f64 = 100.0;

/// A rectangle of reference cells: columns `x0..x0 + w`, rows `y0..y0 + h`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GridExtent {
    pub x0: i32,
    pub y0: i32,
    pub w: u32,
    pub h: u32,
}

/// A model colour counts as visibly non-black from 4/255 in some channel
/// (display units).
pub const VISIBLE: f64 = 4.0 / 255.0;
/// How far above row 0 [`top_row`] looks at most.
const TOP_SEARCH: i32 = 1000;

/// The highest reference row whose scene is still visibly non-black (ruling
/// RS-M3): going up from row 0, the last row in which some column's model
/// colour (§4.4, φ = 0, at the cell's centre) reaches [`VISIBLE`]. Above it
/// lies the fogged far water beyond the pool's edge (z = 500), black.
/// Derived once from the model: row −66.
pub fn top_row() -> i32 {
    static TOP: OnceLock<i32> = OnceLock::new();
    *TOP.get_or_init(|| {
        let visible = |y: i32| {
            (0..WIDTH as i32).any(|x| {
                shade(CAM_L, camera_ray(f64::from(x), f64::from(y)), 0.0)
                    .iter()
                    .any(|&v| v >= VISIBLE)
            })
        };
        let mut y = 0;
        while y > -TOP_SEARCH && visible(y - 1) {
            y -= 1;
        }
        y
    })
}

/// Places an `ew` × `eh`-unit view (a `fit_inside(320, 240)` extent), as
/// (left, top, right, bottom) in columns and rows (ruling RS-M3). The
/// columns are centred on 160. The rows are centred on row 100 unless that
/// would show rows above [`top_row`]; then the top sits at [`top_row`] and
/// the rest goes below. This is continuous in aspect: 4:3 and wider (200
/// rows) stay centred, and tall shapes are centred down to the aspect whose
/// centred top reaches [`top_row`] (≈ 0.80 for row −66), then anchored. As
/// [`top_row`] ≤ 0 and the view has ≥ 200 rows, rows 0..200 stay inside.
fn place(ew: f64, eh: f64) -> (f64, f64, f64, f64) {
    let (cx, cy) = (WIDTH as f64 / 2.0, HEIGHT as f64 / 2.0);
    let rows = eh / ROW_UNITS;
    let top = (cy - rows / 2.0).max(f64::from(top_row()));
    (cx - ew / 2.0, top, cx + ew / 2.0, top + rows)
}

/// The output's view, (left, top, right, bottom) in columns and rows:
/// `Framing::fit_inside(320, 240)` placed by [`place`]. Both styles draw
/// it (`pass::view_transform`).
pub fn view_rect(frame: &Framing) -> (f64, f64, f64, f64) {
    let (ew, eh) = frame.fit_inside(REF_W, REF_H);
    place(ew, eh)
}

/// The grid's reference rectangle: [`view_rect`] at the output's aspect
/// clamped to 1:4..4:1 (beyond it the grid's edge cells repeat). A
/// degenerate frame counts as 4:3.
pub fn reference_rect(frame: &Framing) -> (f64, f64, f64, f64) {
    let a = frame.aspect();
    if a.is_finite() && (MIN_ASPECT..=MAX_ASPECT).contains(&a) {
        return view_rect(frame);
    }
    let a = if a.is_finite() {
        a.clamp(MIN_ASPECT, MAX_ASPECT)
    } else {
        REF_W / REF_H
    };
    if a >= REF_W / REF_H {
        place(REF_H * a, REF_H)
    } else {
        place(REF_W, REF_W / a)
    }
}

impl GridExtent {
    /// The cells the reference rectangle touches, rounded outward to
    /// multiples of 16.
    pub fn from_framing(frame: &Framing) -> GridExtent {
        // Exact edges (4:3's 0 and 320) must not spill into a neighbour.
        const EPS: f64 = 1e-9;
        let (l, t, r, b) = reference_rect(frame);
        let down = |v: f64| ((v + EPS).floor() as i32).div_euclid(CELL_STEP) * CELL_STEP;
        let up = |v: f64| {
            let end = (v - EPS).ceil() as i32;
            (end + CELL_STEP - 1).div_euclid(CELL_STEP) * CELL_STEP
        };
        let (x0, y0) = (down(l), down(t));
        GridExtent {
            x0,
            y0,
            w: (up(r) - x0) as u32,
            h: (up(b) - y0) as u32,
        }
    }

    pub fn cells(&self) -> usize {
        self.w as usize * self.h as usize
    }

    /// Whether cell (x, y) lies in the extent.
    pub fn contains(&self, x: i32, y: i32) -> bool {
        (self.x0..self.x0 + self.w as i32).contains(&x)
            && (self.y0..self.y0 + self.h as i32).contains(&y)
    }

    /// Cell (x, y)'s index in a [`Grid`]'s row-major arrays.
    pub fn index(&self, x: i32, y: i32) -> usize {
        debug_assert!(self.contains(x, y));
        (y - self.y0) as usize * self.w as usize + (x - self.x0) as usize
    }
}

impl From<&Framing> for GridExtent {
    fn from(frame: &Framing) -> GridExtent {
        GridExtent::from_framing(frame)
    }
}

/// The picture's 190 indices, and the model colour's quantisation to them
/// (6-bit RGB, Euclidean, the lowest index on a tie).
pub struct Quantiser {
    entries: Vec<(u8, [f64; 3])>,
    /// Per edge (left, right, top, bottom), whether the darker entry of a
    /// checker pair sits on even `x + y` (see [`Quantiser::dithered`]).
    darker_even: [bool; 4],
    /// Per row 0..200, the picture's 2×2 tone at its (left, right) edge
    /// minus the model's there, 6-bit units (see [`side_bias`]).
    side_bias: Vec<[[f64; 3]; 2]>,
}

/// Over how many outside columns the 16:9 sides blend from the picture's
/// edge tone into the model.
pub const SIDE_BLEND: i32 = 6;

/// Per row 0..200, the picture's tone minus the model's (φ = 0, 6-bit
/// units) at the (left, right) edge: the mean over the edge's two columns
/// and the 2×2 block's two rows. The outside cells add it, fading out over
/// [`SIDE_BLEND`] columns, so the picture's own darker edge column and the
/// model's small offset there show no line.
pub fn side_bias(data: &Data) -> Vec<[[f64; 3]; 2]> {
    let mean = |cols: [usize; 2], y: usize| {
        let y0 = y & !1;
        let mut d = [0.0; 3];
        for r in [y0, y0 + 1] {
            for x in cols {
                let pic = data.pal[usize::from(data.bg[r * WIDTH + x])].map(f64::from);
                let model = shade(CAM_L, camera_ray(x as f64, r as f64), 0.0);
                (0..3).for_each(|k| d[k] += (pic[k] - 63.0 * model[k]) / 4.0);
            }
        }
        d
    };
    (0..HEIGHT)
        .map(|y| [mean([0, 1], y), mean([WIDTH - 2, WIDTH - 1], y)])
        .collect()
}

/// How many of a colour's nearest entries [`Quantiser::dithered`] pairs.
pub const DITHER_CANDIDATES: usize = 4;
/// The band along each edge in which the picture's checker phase is
/// measured, in cells.
pub const PHASE_BAND: usize = 8;

/// An entry's brightness for ordering a checker pair: `3R + 6G + B`, then
/// the lower index counts as the lighter.
fn lighter(pal: &[[u8; 3]; 256], a: u8, b: u8) -> bool {
    let lum = |i: u8| {
        let [r, g, b] = pal[usize::from(i)].map(u32::from);
        3 * r + 6 * g + b
    };
    (lum(a), std::cmp::Reverse(a)) > (lum(b), std::cmp::Reverse(b))
}

/// The edge an outside cell continues: 0 left, 1 right, 2 top, 3 bottom (a
/// corner counts as the left or right edge's).
fn edge(x: i32, y: i32) -> usize {
    if x < 0 {
        0
    } else if x >= WIDTH as i32 {
        1
    } else if y < 0 {
        2
    } else {
        3
    }
}

impl Quantiser {
    pub fn new(data: &Data) -> Quantiser {
        let mut used = [false; 256];
        data.bg.iter().for_each(|&i| used[usize::from(i)] = true);
        let entries = (0..=255u8)
            .filter(|&i| used[usize::from(i)])
            .map(|i| (i, data.pal[usize::from(i)].map(f64::from)))
            .collect();
        Quantiser {
            entries,
            darker_even: checker_phases(data),
            side_bias: side_bias(data),
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// `c` in 6-bit units (the model's colour · 63).
    pub fn nearest(&self, c: [f64; 3]) -> u8 {
        self.ranked(c, 1)[0].1
    }

    /// The `k` entries nearest `c`, nearest first (the lowest index first
    /// on a tie).
    fn ranked(&self, c: [f64; 3], k: usize) -> Vec<(f64, u8)> {
        let mut near: Vec<(f64, u8)> = Vec::with_capacity(k + 1);
        for &(i, p) in &self.entries {
            let d = (0..3).map(|q| (p[q] - c[q]).powi(2)).sum::<f64>();
            if near.len() == k && d >= near[k - 1].0 {
                continue;
            }
            // Entries come in index order, so a tie stays behind.
            let at = near.partition_point(|&(e, _)| e <= d);
            near.insert(at, (d, i));
            near.truncate(k);
        }
        near
    }

    /// The checker pair for `c` (ruling RS-M1): of `c`'s
    /// [`DITHER_CANDIDATES`] nearest entries, the two (possibly the same one
    /// twice) whose even mix is nearest `c`, as (lighter, darker).
    pub fn pair(&self, c: [f64; 3], pal: &[[u8; 3]; 256]) -> (u8, u8) {
        let near = self.ranked(c, DITHER_CANDIDATES);
        let colour = |i: u8| pal[usize::from(i)].map(f64::from);
        let mut best = (f64::INFINITY, near[0].1, near[0].1);
        for (n, &(_, a)) in near.iter().enumerate() {
            for &(_, b) in &near[n..] {
                let (pa, pb) = (colour(a), colour(b));
                let d = (0..3)
                    .map(|k| ((pa[k] + pb[k]) / 2.0 - c[k]).powi(2))
                    .sum::<f64>();
                if d < best.0 {
                    best = (d, a, b);
                }
            }
        }
        let (_, a, b) = best;
        if lighter(pal, b, a) { (b, a) } else { (a, b) }
    }

    /// Outside cell (x, y)'s index for model colour `c`: [`Quantiser::pair`]
    /// laid out in the picture's checker, with the phase the picture shows
    /// along the edge the cell continues.
    pub fn dithered(&self, c: [f64; 3], pal: &[[u8; 3]; 256], x: i32, y: i32) -> u8 {
        let (light, dark) = self.pair(c, pal);
        let even = (x + y).rem_euclid(2) == 0;
        if even == self.darker_even[edge(x, y)] {
            dark
        } else {
            light
        }
    }

    /// Per edge (left, right, top, bottom), whether the darker entry sits on
    /// even `x + y`.
    pub fn darker_even(&self) -> [bool; 4] {
        self.darker_even
    }
}

/// The picture's checker phase along each edge: over the 2×2 checker blocks
/// (`a b / b a`, a ≠ b) whose top-left cell lies within [`PHASE_BAND`] cells
/// of it, whether the darker entry sits on even `x + y` more often. A tie
/// takes the whole picture's majority.
pub fn checker_phases(data: &Data) -> [bool; 4] {
    let at = |x: usize, y: usize| data.bg[y * WIDTH + x];
    let count = |xs: std::ops::Range<usize>, ys: std::ops::Range<usize>| {
        let (mut dark, mut light) = (0u32, 0u32);
        for y in ys {
            for x in xs.clone() {
                let (a, b) = (at(x, y), at(x + 1, y));
                if a != b && a == at(x + 1, y + 1) && b == at(x, y + 1) {
                    let (even, odd) = if (x + y) % 2 == 0 { (a, b) } else { (b, a) };
                    if lighter(&data.pal, odd, even) {
                        dark += 1;
                    } else {
                        light += 1;
                    }
                }
            }
        }
        (dark, light)
    };
    let (w, h, band) = (WIDTH - 1, HEIGHT - 1, PHASE_BAND);
    let (all_dark, all_light) = count(0..w, 0..h);
    [
        count(0..band, 0..h),
        count(w - band..w, 0..h),
        count(0..w, 0..band),
        count(0..w, h - band..h),
    ]
    .map(|(dark, light)| match dark.cmp(&light) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => all_dark > all_light,
    })
}

/// The strip cell of reference cell (x, y), as the maps were traced: a
/// window entry `band·158 + col` of map 0, or [`NO_LIST`].
pub fn strip_cell(x: f64, y: f64) -> u16 {
    let Some(h) = strip_path(CAM_L, camera_ray(x, y)) else {
        return NO_LIST;
    };
    if h.a > STRIP_A_MAX {
        return NO_LIST;
    }
    let k = fog_k(&h);
    let red = (k * col_plus(h.a, h.b) + 0.5).floor();
    let green = (k * (row(h.a, h.b) + 1.0) + 0.5).floor();
    if (1.0..=WINDOW_COLUMNS as f64).contains(&red) && (1.0..=34.0).contains(&green) {
        let (band, col) = (34 - green as u16, red as u16 - 1);
        // Map 0: the `m·8192` term is 0.
        band * WINDOW_COLUMNS as u16 + col
    } else {
        NO_LIST
    }
}

/// Classic's static maps over an extent: per cell the `pixel_map` entry
/// (`m·8192 + band·158 + col`, or [`NO_LIST`]) and the background index.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    pub extent: GridExtent,
    pub texel: Vec<u16>,
    pub bg: Vec<u8>,
}

/// Builds the grid on the CPU, in f64, over the available cores (the result
/// does not depend on their number).
pub fn build(data: &Data, extent: GridExtent) -> Grid {
    let quantiser = Quantiser::new(data);
    let (w, h) = (extent.w as usize, extent.h as usize);
    let mut texel = vec![NO_LIST; w * h];
    let mut bg = vec![0u8; w * h];
    if w * h == 0 {
        return Grid { extent, texel, bg };
    }
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let rows_each = h.div_ceil(threads);
    std::thread::scope(|s| {
        let chunks = texel
            .chunks_mut(rows_each * w)
            .zip(bg.chunks_mut(rows_each * w));
        for (c, (texel, bg)) in chunks.enumerate() {
            let quantiser = &quantiser;
            s.spawn(move || {
                for (i, (t, g)) in texel.iter_mut().zip(bg.iter_mut()).enumerate() {
                    let x = extent.x0 + (i % w) as i32;
                    let y = extent.y0 + (c * rows_each + i / w) as i32;
                    (*t, *g) = cell(data, quantiser, x, y);
                }
            });
        }
    });
    Grid { extent, texel, bg }
}

fn cell(data: &Data, quantiser: &Quantiser, x: i32, y: i32) -> (u16, u8) {
    if (0..WIDTH as i32).contains(&x) && (0..HEIGHT as i32).contains(&y) {
        let at = y as usize * WIDTH + x as usize;
        return (data.pixel_map[at], data.bg[at]);
    }
    let (fx, fy) = (f64::from(x), f64::from(y));
    let mut c = shade(CAM_L, camera_ray(fx, fy), 0.0).map(|v| v * 63.0);
    if (0..HEIGHT as i32).contains(&y) {
        // The sides blend from the picture's edge tone into the model.
        let (side, dist) = if x < 0 {
            (0, -x)
        } else {
            (1, x - WIDTH as i32 + 1)
        };
        let weight = f64::from(SIDE_BLEND + 1 - dist).max(0.0) / f64::from(SIDE_BLEND + 1);
        let bias = quantiser.side_bias[y as usize][side];
        (0..3).for_each(|k| c[k] = (c[k] + weight * bias[k]).max(0.0));
    }
    let bg = quantiser.dithered(c, &data.pal, x, y);
    (strip_cell(fx, fy), bg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::MAP_STRIDE;
    use crate::scene::shade;
    use crate::strip::tests::data;
    use std::time::Instant;

    fn framing(width: u32, height: u32) -> Framing {
        Framing { width, height }
    }

    /// The cells holding the output's pixel centres: (first column, last
    /// column, first row, last row).
    fn centre_cells(frame: &Framing) -> (i32, i32, i32, i32) {
        let (l, t, r, b) = view_rect(frame);
        let kx = (r - l) / f64::from(frame.width);
        let ky = (b - t) / f64::from(frame.height);
        let col = |p: f64| (l + (p + 0.5) * kx).floor() as i32;
        let row = |p: f64| (t + (p + 0.5) * ky).floor() as i32;
        (
            col(0.0),
            col(f64::from(frame.width - 1)),
            row(0.0),
            row(f64::from(frame.height - 1)),
        )
    }

    #[test]
    fn the_grid_extends_the_frame() {
        let data = data();
        let wide = framing(1920, 1080);
        let tall = framing(1080, 1920);

        // The reference rectangles, from `fit_inside(320, 240)`.
        let (l, t, r, b) = reference_rect(&wide);
        assert!(
            (l + 53.333).abs() < 1e-3 && (r - 373.333).abs() < 1e-3,
            "{l} {r}"
        );
        assert!(t.abs() < 1e-9 && (b - 200.0).abs() < 1e-9, "{t} {b}");
        assert_eq!(centre_cells(&wide), (-54, 373, 0, 199));
        // Tall: anchored at the top visible row (RS-M3), not centred on row
        // 100 (which would put the top at −137.04).
        let (l, t, r, b) = reference_rect(&tall);
        assert!(l.abs() < 1e-9 && (r - 320.0).abs() < 1e-9, "{l} {r}");
        assert!(
            (t + 66.0).abs() < 1e-9 && (b - 408.074).abs() < 1e-3,
            "{t} {b}"
        );
        assert_eq!(centre_cells(&tall), (0, 319, -66, 407));

        // Rounded outward to 16 cells.
        let ew = GridExtent::from(&wide);
        assert_eq!(
            ew,
            GridExtent {
                x0: -64,
                y0: 0,
                w: 448,
                h: 208
            }
        );
        let et = GridExtent::from(&tall);
        assert_eq!(
            et,
            GridExtent {
                x0: 0,
                y0: -80,
                w: 320,
                h: 496
            }
        );
        for (frame, e) in [(wide, ew), (tall, et)] {
            let (c0, c1, r0, r1) = centre_cells(&frame);
            assert!(e.contains(c0, r0) && e.contains(c1, r1), "{e:?}");
            assert_eq!(e.x0 % 16, 0);
            assert_eq!(e.y0 % 16, 0);
            assert_eq!(e.w % 16, 0);
            assert_eq!(e.h % 16, 0);
        }
        assert_eq!(
            GridExtent::from(&framing(1600, 1200)),
            GridExtent {
                x0: 0,
                y0: 0,
                w: 320,
                h: 208
            }
        );

        // Inside cells are the original's; outside, strip cells continue
        // left of column 0 (16:9) and above row 0 (9:16).
        let gw = build(data, ew);
        let gt = build(data, et);
        for g in [&gw, &gt] {
            for y in 0..HEIGHT as i32 {
                for x in 0..WIDTH as i32 {
                    let at = y as usize * WIDTH + x as usize;
                    let i = g.extent.index(x, y);
                    assert_eq!(g.texel[i], data.pixel_map[at], "({x}, {y})");
                    assert_eq!(g.bg[i], data.bg[at], "({x}, {y})");
                }
            }
        }
        let strip_outside = |g: &Grid, pick: &dyn Fn(i32, i32) -> bool| {
            let mut n = 0;
            for y in g.extent.y0..g.extent.y0 + g.extent.h as i32 {
                for x in g.extent.x0..g.extent.x0 + g.extent.w as i32 {
                    if pick(x, y) && g.texel[g.extent.index(x, y)] != NO_LIST {
                        n += 1;
                    }
                }
            }
            n
        };
        let left = strip_outside(&gw, &|x, _| x < 0);
        let above = strip_outside(&gt, &|_, y| y < 0);
        eprintln!("strip cells: left of column 0 {left}, above row 0 {above}");
        assert!(left > 0 && above > 0);
        // Outside the frame only the picture's indices and map 0's cells.
        let quantiser = Quantiser::new(data);
        assert_eq!(quantiser.len(), 190);
        for g in [&gw, &gt] {
            assert!(g.texel.iter().all(|&t| t == NO_LIST || t < 3 * MAP_STRIDE));
            assert!(g.bg.iter().all(|&i| i < 192));
        }

        // The clamp limits, and their build time.
        let wide4 = GridExtent::from(&framing(4000, 1000));
        let tall4 = GridExtent::from(&framing(1000, 4000));
        assert_eq!(GridExtent::from(&framing(8000, 1000)), wide4);
        assert_eq!(GridExtent::from(&framing(1000, 8000)), tall4);
        assert_eq!(
            GridExtent::from(&framing(0, 0)),
            GridExtent::from(&framing(4, 3))
        );
        assert_eq!((wide4.w, wide4.h, tall4.w, tall4.h), (960, 208, 320, 1088));
        for e in [wide4, tall4] {
            assert!(e.cells() <= 410_000, "{e:?}");
            let start = Instant::now();
            let g = build(data, e);
            let took = start.elapsed().as_secs_f64();
            eprintln!(
                "build {e:?} ({} cells): {took:.3} s ({})",
                e.cells(),
                if cfg!(debug_assertions) {
                    "debug"
                } else {
                    "release"
                }
            );
            assert_eq!(g.texel.len(), e.cells());
            if !cfg!(debug_assertions) {
                assert!(took < 0.25, "{took} s");
            }
        }

        // A 2-cell aspect change inside one 16-cell step keeps the extent,
        // so the pass's grid is not rebuilt.
        // 1938×1080: the rectangle 2 columns wider on each side.
        let (l2, _, r2, _) = reference_rect(&framing(1938, 1080));
        assert!((l2 - (-55.333)).abs() < 0.01 && (r2 - 375.333).abs() < 0.01);
        assert_eq!(GridExtent::from(&framing(1938, 1080)), ew);
    }

    #[test]
    fn tall_shapes_anchor_at_the_top_visible_row() {
        // Derived from the model: row −66 is visible (the water's edge),
        // row −67 is not.
        assert_eq!(top_row(), -66);
        let brightest = |y: i32| {
            (0..WIDTH as i32)
                .flat_map(|x| shade(CAM_L, camera_ray(f64::from(x), f64::from(y)), 0.0))
                .fold(0.0f64, f64::max)
        };
        assert!(brightest(-66) >= VISIBLE && brightest(-67) < VISIBLE);

        // Wide shapes are unchanged: 200 rows, centred.
        for (w, h) in [(1600, 1200), (1920, 1080), (4000, 1000)] {
            let (_, t, _, b) = view_rect(&framing(w, h));
            assert!(t.abs() < 1e-9 && (b - 200.0).abs() < 1e-9, "{w}x{h}");
        }
        // From 4:3 to 1:4 the top moves continuously from 0 to −66, then
        // holds; the original's rows 0..200 are always inside; columns stay
        // 0..320.
        let mut last = 0.0;
        for h in 1200..=6400 {
            let f = framing(1600, h);
            let (l, t, r, b) = view_rect(&f);
            assert!(l.abs() < 1e-9 && (r - 320.0).abs() < 1e-9);
            assert!(t <= 1e-9 && b >= 200.0 - 1e-9, "{h}: {t} {b}");
            assert!(t >= -66.0 - 1e-9, "{h}: {t}");
            assert!(t <= last + 1e-9 && last - t < 0.1, "{h}: {last} -> {t}");
            last = t;
            assert_eq!(reference_rect(&f), view_rect(&f));
        }
        assert!((last + 66.0).abs() < 1e-9);
        // Centred down to the aspect where the centred top is −66 (332
        // rows, ≈ 0.803), anchored narrower.
        let (_, t, _, _) = view_rect(&framing(1650, 2000));
        assert!((t - (100.0 - 2000.0 * 320.0 / 1650.0 / 1.2 / 2.0)).abs() < 1e-9);
        assert!(t > -62.0, "{t}");
        let (_, t, _, b) = view_rect(&framing(1080, 1920));
        assert!(t == -66.0 && (b - 408.074).abs() < 1e-3);
        // Beyond the 1:4 clamp the grid keeps the same top.
        let (_, t, _, _) = reference_rect(&framing(1000, 8000));
        assert_eq!(t, -66.0);
    }

    /// The share of horizontally adjacent cells that differ, and the mean
    /// 6-bit distance of 2×2 block means from the original's, over the
    /// frame.
    fn texture(data: &Data, img: &[u8]) -> (f64, f64) {
        let at = |x: usize, y: usize| img[y * WIDTH + x];
        let colour = |i: u8| data.pal[usize::from(i)].map(f64::from);
        let mut differ = 0;
        for y in 0..HEIGHT {
            for x in 0..WIDTH - 1 {
                differ += usize::from(at(x, y) != at(x + 1, y));
            }
        }
        let (mut err, mut blocks) = (0.0, 0.0);
        for y in (0..HEIGHT).step_by(2) {
            for x in (0..WIDTH).step_by(2) {
                let mean = |f: &dyn Fn(usize, usize) -> u8, k: usize| {
                    [(0, 0), (1, 0), (0, 1), (1, 1)]
                        .iter()
                        .map(|&(dx, dy)| colour(f(x + dx, y + dy))[k])
                        .sum::<f64>()
                        / 4.0
                };
                let orig = |x: usize, y: usize| data.bg[y * WIDTH + x];
                err += (0..3)
                    .map(|k| (mean(&at, k) - mean(&orig, k)).abs())
                    .sum::<f64>()
                    / 3.0;
                blocks += 1.0;
            }
        }
        (differ as f64 / (HEIGHT * (WIDTH - 1)) as f64, err / blocks)
    }

    #[test]
    fn the_extension_dithers_like_the_picture() {
        let data = data();
        let quantiser = Quantiser::new(data);
        // The picture's checker phase, measured along each edge: the left
        // edge's blocks put the lighter entry on even x + y 93 to 47, the
        // top's the darker 77 to 59, the bottom's the lighter 156 to 139;
        // the right edge ties at 59 and takes the picture's majority
        // (darker 2,689 to 2,468).
        assert_eq!(quantiser.darker_even(), [false, true, true, false]);

        // Inside the frame, against the original: the model flat-quantised
        // changes between horizontal neighbours far less often than the
        // picture; dithered it is as busy, and its 2×2 tone is closer.
        let model: Vec<[f64; 3]> = (0..WIDTH * HEIGHT)
            .map(|i| {
                let (x, y) = ((i % WIDTH) as f64, (i / WIDTH) as f64);
                shade(CAM_L, camera_ray(x, y), 0.0).map(|v| v * 63.0)
            })
            .collect();
        let flat: Vec<u8> = model.iter().map(|&c| quantiser.nearest(c)).collect();
        let dithered: Vec<u8> = model
            .iter()
            .enumerate()
            .map(|(i, &c)| {
                let (x, y) = ((i % WIDTH) as i32, (i / WIDTH) as i32);
                quantiser.dithered(c, &data.pal, x, y)
            })
            .collect();
        let (orig_busy, _) = texture(data, &data.bg);
        let (flat_busy, flat_err) = texture(data, &flat);
        let (dith_busy, dith_err) = texture(data, &dithered);
        eprintln!(
            "neighbours differing: picture {orig_busy:.3}, flat {flat_busy:.3}, \
             dithered {dith_busy:.3}; 2x2 tone error: flat {flat_err:.3}, dithered {dith_err:.3}"
        );
        assert!((0.55..0.70).contains(&orig_busy), "{orig_busy}");
        assert!(flat_busy < 0.30, "{flat_busy}");
        assert!((0.55..0.80).contains(&dith_busy), "{dith_busy}");
        assert!(dith_err < flat_err, "{dith_err} {flat_err}");

        // A pair's even mix is never further from the colour than the
        // nearest entry alone.
        for &c in model.iter().step_by(97) {
            let (a, b) = quantiser.pair(c, &data.pal);
            let mix = |p: [f64; 3]| (0..3).map(|k| (p[k] - c[k]).powi(2)).sum::<f64>();
            let colour = |i: u8| data.pal[usize::from(i)].map(f64::from);
            let even = [0, 1, 2].map(|k| (colour(a)[k] + colour(b)[k]) / 2.0);
            assert!(mix(even) <= mix(colour(quantiser.nearest(c))) + 1e-12);
            assert!(!lighter(&data.pal, b, a));
        }

        // Outside the 16:9 frame's left edge the cells are as busy as the
        // picture's, and every one is one of the picture's indices.
        let g = build(data, GridExtent::from(&framing(1920, 1080)));
        let (mut differ, mut pairs) = (0, 0);
        for y in 0..HEIGHT as i32 {
            for x in -48..-1 {
                let (a, b) = (g.bg[g.extent.index(x, y)], g.bg[g.extent.index(x + 1, y)]);
                differ += usize::from(a != b);
                pairs += 1;
            }
        }
        let busy = differ as f64 / f64::from(pairs);
        eprintln!("left of column 0: neighbours differing {busy:.3}");
        assert!((0.5..0.85).contains(&busy), "{busy}");
        let mut used = [false; 256];
        data.bg.iter().for_each(|&i| used[usize::from(i)] = true);
        assert!(g.bg.iter().all(|&i| used[usize::from(i)]));

        // The sides blend from the picture's edge tone (SIDE_BLEND): the
        // 2×2 tone step across column 0 (and 320) is within the picture's
        // own steps between the blocks next to the edge (without the blend:
        // 2.20 and 1.55).
        let tone = |x: i32, y: i32| {
            [(0, 0), (1, 0), (0, 1), (1, 1)]
                .iter()
                .map(|&(dx, dy)| {
                    let i = g.bg[g.extent.index(x + dx, y + dy)];
                    data.pal[usize::from(i)].map(f64::from).iter().sum::<f64>() / 4.0
                })
                .sum::<f64>()
        };
        for (inside, next_in, outside) in [(0, 2, -2), (318, 316, 320)] {
            let (mut edge, mut within) = (0.0, 0.0);
            for y in (0..HEIGHT as i32).step_by(2) {
                edge += (tone(inside, y) - tone(outside, y)).abs();
                within += (tone(inside, y) - tone(next_in, y)).abs();
            }
            let n = f64::from(HEIGHT as u32 / 2);
            eprintln!(
                "side at column {inside}: step across the edge {:.3}, inside {:.3}",
                edge / n,
                within / n
            );
            assert!(edge / n < 1.3 && edge <= within * 1.5, "{edge} {within}");
        }
    }
}

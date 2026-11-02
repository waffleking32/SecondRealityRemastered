//! Classic outside the frame (spec §4.6, ruling candidate RS6): the
//! reference grid continued past 320×200 with the scene model, one sample a
//! cell. Inside the frame a cell is the original's (`pixel_map`, `bg`);
//! outside, the model's background quantised to the picture's own palette
//! entries, and the strip cell its ray reaches as the maps were traced
//! (with the reflections' fog shift, map 0's timing).
//!
//! Not adapted from the port: the port has no margins.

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

/// The output's reference rectangle, (left, top, right, bottom) in columns
/// and rows: `Framing::fit_inside(320, 240)` centred on (160, row 100), at
/// the output's aspect clamped to 1:4..4:1. A degenerate frame counts as
/// 4:3.
pub fn reference_rect(frame: &Framing) -> (f64, f64, f64, f64) {
    let a = frame.aspect();
    let (ew, eh) = if a.is_finite() && (MIN_ASPECT..=MAX_ASPECT).contains(&a) {
        frame.fit_inside(REF_W, REF_H)
    } else {
        let a = if a.is_finite() {
            a.clamp(MIN_ASPECT, MAX_ASPECT)
        } else {
            REF_W / REF_H
        };
        if a >= REF_W / REF_H {
            (REF_H * a, REF_H)
        } else {
            (REF_W, REF_W / a)
        }
    };
    let (cx, cy) = (WIDTH as f64 / 2.0, HEIGHT as f64 / 2.0);
    let rows = eh / ROW_UNITS;
    (
        cx - ew / 2.0,
        cy - rows / 2.0,
        cx + ew / 2.0,
        cy + rows / 2.0,
    )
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

/// The nearest of the picture's 190 indices to a model colour, at the full
/// palette (6-bit RGB, Euclidean, the lowest index on a tie).
pub struct Quantiser {
    entries: Vec<(u8, [f64; 3])>,
}

impl Quantiser {
    pub fn new(data: &Data) -> Quantiser {
        let mut used = [false; 256];
        data.bg.iter().for_each(|&i| used[usize::from(i)] = true);
        let entries = (0..=255u8)
            .filter(|&i| used[usize::from(i)])
            .map(|i| (i, data.pal[usize::from(i)].map(f64::from)))
            .collect();
        Quantiser { entries }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// `c` in 6-bit units (the model's colour · 63).
    pub fn nearest(&self, c: [f64; 3]) -> u8 {
        let mut best = (f64::INFINITY, 0u8);
        for &(i, p) in &self.entries {
            let d = (0..3).map(|k| (p[k] - c[k]).powi(2)).sum::<f64>();
            if d < best.0 {
                best = (d, i);
            }
        }
        best.1
    }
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
    let c = shade(CAM_L, camera_ray(fx, fy), 0.0);
    (strip_cell(fx, fy), quantiser.nearest(c.map(|v| v * 63.0)))
}

/// The last grid built, rebuilt only when the extent changes.
#[derive(Debug, Default)]
pub struct GridCache {
    grid: Option<Grid>,
    builds: usize,
}

impl GridCache {
    pub fn new() -> GridCache {
        GridCache::default()
    }

    /// The grid for `frame`'s extent, built synchronously if it is new.
    pub fn get(&mut self, data: &Data, frame: &Framing) -> &Grid {
        let extent = GridExtent::from_framing(frame);
        if self.grid.as_ref().is_none_or(|g| g.extent != extent) {
            self.grid = Some(build(data, extent));
            self.builds += 1;
        }
        self.grid.as_ref().expect("built above")
    }

    /// How many grids were built so far.
    pub fn builds(&self) -> usize {
        self.builds
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::MAP_STRIDE;
    use crate::strip::tests::data;
    use std::time::Instant;

    fn framing(width: u32, height: u32) -> Framing {
        Framing { width, height }
    }

    /// The cells holding the output's pixel centres: (first column, last
    /// column, first row, last row).
    fn centre_cells(frame: &Framing) -> (i32, i32, i32, i32) {
        let (ew, eh) = frame.fit_inside(REF_W, REF_H);
        let rows = eh / ROW_UNITS;
        let (l, t) = (160.0 - ew / 2.0, 100.0 - rows / 2.0);
        let kx = ew / f64::from(frame.width);
        let ky = rows / f64::from(frame.height);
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
        let (l, t, r, b) = reference_rect(&tall);
        assert!(l.abs() < 1e-9 && (r - 320.0).abs() < 1e-9, "{l} {r}");
        assert!(
            (t + 137.037).abs() < 1e-3 && (b - 337.037).abs() < 1e-3,
            "{t} {b}"
        );
        assert_eq!(centre_cells(&tall), (0, 319, -137, 336));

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
                y0: -144,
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

        // A 2-cell aspect change inside one 16-cell step reuses the grid.
        let mut cache = GridCache::new();
        let first = cache.get(data, &wide).extent;
        // 1938×1080: the rectangle 2 columns wider on each side.
        let (l2, _, r2, _) = reference_rect(&framing(1938, 1080));
        assert!((l2 - (-55.333)).abs() < 0.01 && (r2 - 375.333).abs() < 0.01);
        assert_eq!(cache.get(data, &framing(1938, 1080)).extent, first);
        assert_eq!(cache.builds(), 1);
        assert_eq!(cache.get(data, &tall).extent, et);
        assert_eq!(cache.builds(), 2);
    }
}

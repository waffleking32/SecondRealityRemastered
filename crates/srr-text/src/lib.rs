//! The shared glyph distance-field builder (ALKU spec
//! `docs/superpowers/specs/2026-11-02-remastered-alku-design.md` §4.7.1, ruling AK6, and the
//! controller's CS3 ruling: one builder for ALKU, CRED and ENDSCRL).
//!
//! A part hands over its glyphs as coverage bitmaps ([`Glyph`], 0–1 per font pixel) in a
//! [`Font`] whose `pixel` is one font pixel's size in the part's own units. [`build`] turns
//! them into one signed-distance [`Atlas`]:
//!
//! 1. each bitmap is padded with zero coverage by [`pad`] source pixels a side, so at least
//!    [`FIELD_RANGE`] units of field surround the ink;
//! 2. it is upsampled [`UPSAMPLE`]× in each axis with separable Catmull–Rom, at the sample
//!    centres `(j + 0.5)/8 − 0.5` source pixels;
//! 3. it is thresholded at [`THRESHOLD`];
//! 4. an exact two-pass Euclidean distance transform (Felzenszwalb–Huttenlocher) with sample
//!    spacing `pixel/8` gives the signed distance in units (negative inside), clamped to
//!    ±[`FIELD_RANGE`];
//! 5. the cells are shelf-packed in input order, one texel apart, as `R16Float` bits.
//!
//! [`mask_stats`] measures steps 2–3 against the coverage: the parts' tests use it.
//!
//! The crate is GPU-free and has no dependencies.

/// The upsampling factor in each axis.
pub const UPSAMPLE: usize = 8;
/// The coverage threshold of the upsampled mask.
pub const THRESHOLD: f64 = 0.5;
/// The field is clamped to ±this many units, and at least this much surrounds the ink.
pub const FIELD_RANGE: f32 = 2.0;
/// The widest atlas [`build`] packs: shelves wrap before this many texels.
pub const MAX_ATLAS_WIDTH: u32 = 4096;
/// The tallest atlas [`build`] packs: past it, it panics. With [`MAX_ATLAS_WIDTH`] it keeps
/// the atlas within a texture side every wgpu device supports by default (8,192).
pub const MAX_ATLAS_HEIGHT: u32 = 4096;

/// One glyph's coverage: `width` × `rows` font pixels, row-major, each 0–1.
#[derive(Clone, Debug, PartialEq)]
pub struct Glyph {
    /// The character the part places it as; its [`Atlas::cells`] index.
    pub ch: u8,
    pub width: usize,
    pub rows: usize,
    pub coverage: Vec<f32>,
}

/// A part's glyphs, and one font pixel's size in the part's units (x, y).
#[derive(Clone, Debug, PartialEq)]
pub struct Font {
    pub pixel: [f32; 2],
    pub glyphs: Vec<Glyph>,
}

/// One glyph's place in the atlas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    /// Texel x, y, width, height.
    pub rect: [u32; 4],
    /// The padded quad's size in units.
    pub size: [f32; 2],
    /// The padded quad's top-left relative to the glyph's ink origin, in units: −pad·pixel.
    pub origin: [f32; 2],
}

/// The distance-field atlas: `width` × `height` `R16Float` texels (bit patterns, row-major),
/// ready for `queue.write_texture`, and each character's [`Cell`].
#[derive(Clone, PartialEq)]
pub struct Atlas {
    pub width: u32,
    pub height: u32,
    pub texels: Vec<u16>,
    pub cells: [Option<Cell>; 256],
}

impl std::fmt::Debug for Atlas {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Atlas")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("cells", &self.cells.iter().flatten().count())
            .finish_non_exhaustive()
    }
}

/// [`mask_stats`]'s measurements of the thresholded masks against the coverage.
///
/// On a font with no ink at all, the ratios have nothing to measure: `area_ratio` is NaN
/// (0/0), `min_ratio` is +∞ and `max_ratio` is −∞. The cell counts are still exact.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stats {
    /// Σ mask area / Σ coverage over every glyph with ink, areas in font pixels.
    pub area_ratio: f64,
    /// The smallest and largest per-glyph ratio.
    pub min_ratio: f64,
    pub max_ratio: f64,
    /// The largest |box-filtered mask − coverage| over every source cell.
    pub worst_cell: f64,
    /// The source cells measured (every glyph's `width` × `rows`).
    pub cells: usize,
    /// Of those, the ones whose round trip is within 1/3.
    pub cells_within_third: usize,
}

/// The pad rule: `⌈2/pixel⌉ + 1` source pixels a side, (x, y). ALKU and CRED (1 × 0.6) get
/// 3 × 5, ENDSCRL (1 × 1.2) 3 × 3.
pub fn pad(pixel: [f32; 2]) -> [usize; 2] {
    // The small bias keeps an exact quotient (2/1) from rounding up past itself.
    let side = |p: f32| (f64::from(FIELD_RANGE) / f64::from(p) - 1e-9).ceil() as usize + 1;
    [side(pixel[0]), side(pixel[1])]
}

/// A glyph's thresholded 8× mask over its padded extent.
struct Mask {
    pad: [usize; 2],
    width: usize,
    height: usize,
    inside: Vec<bool>,
}

/// The Catmull–Rom taps of the `n`-sample upsampling of `len` source pixels: per sample,
/// the first tap's source index and the four weights.
fn taps(len: usize) -> Vec<(isize, [f64; 4])> {
    (0..len * UPSAMPLE)
        .map(|j| {
            let s = (j as f64 + 0.5) / UPSAMPLE as f64 - 0.5;
            let i = s.floor();
            let t = s - i;
            let (t2, t3) = (t * t, t * t * t);
            let w = [
                0.5 * (-t + 2.0 * t2 - t3),
                0.5 * (2.0 - 5.0 * t2 + 3.0 * t3),
                0.5 * (t + 4.0 * t2 - 3.0 * t3),
                0.5 * (-t2 + t3),
            ];
            (i as isize - 1, w)
        })
        .collect()
}

/// Steps 1–3: pad, upsample with separable Catmull–Rom, threshold.
fn mask(glyph: &Glyph, pad: [usize; 2]) -> Mask {
    assert_eq!(
        glyph.coverage.len(),
        glyph.width * glyph.rows,
        "glyph {:#04x}: coverage is not width × rows",
        glyph.ch
    );
    let (pw, ph) = (glyph.width + 2 * pad[0], glyph.rows + 2 * pad[1]);
    let source = |x: isize, y: isize| -> f64 {
        let (gx, gy) = (x - pad[0] as isize, y - pad[1] as isize);
        if gx < 0 || gy < 0 || gx >= glyph.width as isize || gy >= glyph.rows as isize {
            0.0
        } else {
            f64::from(glyph.coverage[gy as usize * glyph.width + gx as usize])
        }
    };
    let (tx, ty) = (taps(pw), taps(ph));
    let (width, height) = (tx.len(), ty.len());
    // Horizontal pass, per source row.
    let mut rows = vec![0.0f64; width * ph];
    for y in 0..ph {
        for (j, &(first, w)) in tx.iter().enumerate() {
            rows[y * width + j] = (0..4)
                .map(|k| w[k] * source(first + k as isize, y as isize))
                .sum();
        }
    }
    // Vertical pass and the threshold.
    let row = |y: isize, j: usize| -> f64 {
        if y < 0 || y >= ph as isize {
            0.0
        } else {
            rows[y as usize * width + j]
        }
    };
    let mut inside = vec![false; width * height];
    for (i, &(first, w)) in ty.iter().enumerate() {
        for j in 0..width {
            let v: f64 = (0..4).map(|k| w[k] * row(first + k as isize, j)).sum();
            inside[i * width + j] = v >= THRESHOLD;
        }
    }
    Mask {
        pad,
        width,
        height,
        inside,
    }
}

/// Felzenszwalb–Huttenlocher's 1-D squared distance transform with sample spacing `s`:
/// `out[p] = min_q (s·(p − q))² + f[q]`. Infinite entries are no parabola; with none
/// finite the output is infinite.
fn edt_1d(f: &[f64], s: f64, out: &mut [f64], v: &mut [usize], z: &mut [f64]) {
    let n = f.len();
    let s2 = s * s;
    let mut k: isize = -1;
    for q in 0..n {
        if !f[q].is_finite() {
            continue;
        }
        loop {
            if k < 0 {
                k = 0;
                v[0] = q;
                z[0] = f64::NEG_INFINITY;
                z[1] = f64::INFINITY;
                break;
            }
            let p = v[k as usize];
            let (qf, pf) = (q as f64, p as f64);
            let x = ((f[q] + s2 * qf * qf) - (f[p] + s2 * pf * pf)) / (2.0 * s2 * (qf - pf));
            if x <= z[k as usize] {
                k -= 1;
                continue;
            }
            k += 1;
            v[k as usize] = q;
            z[k as usize] = x;
            z[k as usize + 1] = f64::INFINITY;
            break;
        }
    }
    if k < 0 {
        out.fill(f64::INFINITY);
        return;
    }
    let mut k = 0usize;
    for (p, o) in out.iter_mut().enumerate() {
        while z[k + 1] < p as f64 {
            k += 1;
        }
        let d = p as f64 - v[k] as f64;
        *o = s2 * d * d + f[v[k]];
    }
}

/// The exact 2-D squared Euclidean distance, in units², from each sample to the nearest
/// sample where `target` holds: columns first (spacing `sy`), then rows (spacing `sx`).
fn edt_2d(target: &[bool], width: usize, height: usize, sx: f64, sy: f64) -> Vec<f64> {
    let mut grid: Vec<f64> = target
        .iter()
        .map(|&t| if t { 0.0 } else { f64::INFINITY })
        .collect();
    let n = width.max(height);
    let (mut f, mut out) = (vec![0.0; n], vec![0.0; n]);
    let (mut v, mut z) = (vec![0usize; n], vec![0.0f64; n + 1]);
    for x in 0..width {
        for y in 0..height {
            f[y] = grid[y * width + x];
        }
        edt_1d(&f[..height], sy, &mut out[..height], &mut v, &mut z);
        for y in 0..height {
            grid[y * width + x] = out[y];
        }
    }
    for y in 0..height {
        let row = &mut grid[y * width..(y + 1) * width];
        f[..width].copy_from_slice(row);
        edt_1d(&f[..width], sx, &mut out[..width], &mut v, &mut z);
        row.copy_from_slice(&out[..width]);
    }
    grid
}

/// Step 4: the signed field over a mask, in units, clamped to ±[`FIELD_RANGE`].
///
/// A sample's distance is to the nearest sample centre of the other side, less half the
/// finer sample spacing: an axis-aligned edge lies halfway between two samples, so the
/// field's zero is on it, and with square samples (pixel x = y) its value is exact there.
fn field(mask: &Mask, pixel: [f32; 2]) -> Vec<f32> {
    let sx = f64::from(pixel[0]) / UPSAMPLE as f64;
    let sy = f64::from(pixel[1]) / UPSAMPLE as f64;
    let half = 0.5 * sx.min(sy);
    let outside: Vec<bool> = mask.inside.iter().map(|&i| !i).collect();
    let to_inside = edt_2d(&mask.inside, mask.width, mask.height, sx, sy);
    let to_outside = edt_2d(&outside, mask.width, mask.height, sx, sy);
    let range = f64::from(FIELD_RANGE);
    mask.inside
        .iter()
        .zip(to_inside.iter().zip(&to_outside))
        .map(|(&inside, (&di, &dout))| {
            let d = if inside {
                -(dout.sqrt() - half)
            } else {
                di.sqrt() - half
            };
            d.clamp(-range, range) as f32
        })
        .collect()
}

/// Build the atlas: steps 1–5 for every glyph of `font`, in order.
///
/// # Panics
///
/// When two glyphs share a `ch`, when a glyph's coverage is not `width` × `rows`, when a
/// padded cell is wider than [`MAX_ATLAS_WIDTH`], or when the packed atlas is taller than
/// [`MAX_ATLAS_HEIGHT`].
pub fn build(font: &Font) -> Atlas {
    let pad = pad(font.pixel);
    let mut cells: [Option<Cell>; 256] = [None; 256];
    let mut fields = Vec::with_capacity(font.glyphs.len());
    // Shelf packing: the cursor, the shelf's top and height, and the extent used.
    let (mut x, mut y, mut shelf, mut used_width) = (0u32, 0u32, 0u32, 0u32);
    for glyph in &font.glyphs {
        assert!(
            cells[usize::from(glyph.ch)].is_none(),
            "glyph {:#04x} is in the font twice",
            glyph.ch
        );
        let mask = mask(glyph, pad);
        let (w, h) = (mask.width as u32, mask.height as u32);
        assert!(
            w <= MAX_ATLAS_WIDTH,
            "glyph {:#04x}'s cell is {w} texels wide",
            glyph.ch
        );
        if x > 0 && x + w > MAX_ATLAS_WIDTH {
            y += shelf + 1;
            x = 0;
            shelf = 0;
        }
        cells[usize::from(glyph.ch)] = Some(Cell {
            rect: [x, y, w, h],
            size: [
                (glyph.width + 2 * pad[0]) as f32 * font.pixel[0],
                (glyph.rows + 2 * pad[1]) as f32 * font.pixel[1],
            ],
            origin: [
                -(mask.pad[0] as f32) * font.pixel[0],
                -(mask.pad[1] as f32) * font.pixel[1],
            ],
        });
        fields.push(([x, y, w, h], field(&mask, font.pixel)));
        used_width = used_width.max(x + w);
        shelf = shelf.max(h);
        x += w + 1;
    }
    let (width, height) = (used_width, if fields.is_empty() { 0 } else { y + shelf });
    assert!(
        height <= MAX_ATLAS_HEIGHT,
        "the atlas is {height} texels tall, past {MAX_ATLAS_HEIGHT}"
    );
    let mut texels = vec![f32_to_f16(FIELD_RANGE); width as usize * height as usize];
    for ([cx, cy, w, h], field) in fields {
        for row in 0..h as usize {
            let at = (cy as usize + row) * width as usize + cx as usize;
            for (t, &d) in texels[at..at + w as usize]
                .iter_mut()
                .zip(&field[row * w as usize..])
            {
                *t = f32_to_f16(d);
            }
        }
    }
    Atlas {
        width,
        height,
        texels,
        cells,
    }
}

/// Steps 2–3's fidelity: each glyph's mask area against its Σ coverage, and every source
/// cell's box-filtered round trip (the mean of its 8 × 8 samples) against its coverage.
/// Glyphs without coverage count towards the cells but not the ratios.
pub fn mask_stats(font: &Font) -> Stats {
    let pad = pad(font.pixel);
    let samples = (UPSAMPLE * UPSAMPLE) as f64;
    let (mut area_sum, mut coverage_sum) = (0.0f64, 0.0f64);
    let (mut min_ratio, mut max_ratio) = (f64::INFINITY, f64::NEG_INFINITY);
    let (mut worst_cell, mut cells, mut cells_within_third) = (0.0f64, 0usize, 0usize);
    for glyph in &font.glyphs {
        let mask = mask(glyph, pad);
        let area = mask.inside.iter().filter(|&&i| i).count() as f64 / samples;
        let coverage: f64 = glyph.coverage.iter().map(|&c| f64::from(c)).sum();
        if coverage > 0.0 {
            let ratio = area / coverage;
            min_ratio = min_ratio.min(ratio);
            max_ratio = max_ratio.max(ratio);
            area_sum += area;
            coverage_sum += coverage;
        }
        for gy in 0..glyph.rows {
            for gx in 0..glyph.width {
                let (sx, sy) = ((gx + pad[0]) * UPSAMPLE, (gy + pad[1]) * UPSAMPLE);
                let on = (0..UPSAMPLE)
                    .flat_map(|dy| (0..UPSAMPLE).map(move |dx| (sx + dx, sy + dy)))
                    .filter(|&(x, y)| mask.inside[y * mask.width + x])
                    .count();
                let err =
                    (on as f64 / samples - f64::from(glyph.coverage[gy * glyph.width + gx])).abs();
                worst_cell = worst_cell.max(err);
                cells += 1;
                if err <= 1.0 / 3.0 + 1e-12 {
                    cells_within_third += 1;
                }
            }
        }
    }
    Stats {
        area_ratio: area_sum / coverage_sum,
        min_ratio,
        max_ratio,
        worst_cell,
        cells,
        cells_within_third,
    }
}

/// An `f32` as IEEE half-precision bits, rounded to nearest even (`R16Float`).
pub fn f32_to_f16(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xff) as i32;
    let man = bits & 0x007f_ffff;
    if exp == 0xff {
        // Infinity, or a quiet NaN.
        return sign | 0x7c00 | if man != 0 { 0x0200 } else { 0 };
    }
    let e = exp - 127 + 15;
    if e >= 0x1f {
        return sign | 0x7c00;
    }
    if e <= 0 {
        // Subnormal or zero: shift the implicit-1 mantissa into place, rounding.
        if e < -10 {
            return sign;
        }
        let m = man | 0x0080_0000;
        let shift = (14 - e) as u32;
        let half = 1u32 << (shift - 1);
        let rest = m & ((1u32 << shift) - 1);
        let mut out = m >> shift;
        if rest > half || (rest == half && out & 1 == 1) {
            out += 1;
        }
        return sign | out as u16;
    }
    let rest = man & 0x1fff;
    let mut out = ((e as u32) << 10) | (man >> 13);
    if rest > 0x1000 || (rest == 0x1000 && out & 1 == 1) {
        // A carry into the exponent is the correct rounding, up to infinity.
        out += 1;
    }
    sign | out as u16
}

/// Half-precision bits as an `f32`, exactly.
pub fn f16_to_f32(bits: u16) -> f32 {
    let sign = if bits & 0x8000 != 0 { -1.0f32 } else { 1.0 };
    let exp = i32::from((bits >> 10) & 0x1f);
    let man = f32::from(bits & 0x03ff);
    match exp {
        0 => sign * man * 2f32.powi(-24),
        0x1f if man == 0.0 => sign * f32::INFINITY,
        0x1f => f32::NAN,
        _ => sign * (1.0 + man / 1024.0) * 2f32.powi(exp - 15),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(pixel: [f32; 2]) -> Font {
        Font {
            pixel,
            glyphs: vec![Glyph {
                ch: b'#',
                width: 4,
                rows: 4,
                coverage: vec![1.0; 16],
            }],
        }
    }

    fn at(atlas: &Atlas, cell: &Cell, x: usize, y: usize) -> f32 {
        let [cx, cy, ..] = cell.rect;
        f16_to_f32(atlas.texels[(cy as usize + y) * atlas.width as usize + cx as usize + x])
    }

    #[test]
    fn the_pad_rule() {
        assert_eq!(pad([1.0, 0.6]), [3, 5]);
        assert_eq!(pad([1.0, 1.2]), [3, 3]);
        assert_eq!(pad([1.0, 1.0]), [3, 3]);
        let font = square([1.0, 0.6]);
        let atlas = build(&font);
        let cell = atlas.cells[usize::from(b'#')].unwrap();
        assert_eq!(cell.rect, [0, 0, 8 * (4 + 6), 8 * (4 + 10)]);
        assert_eq!(cell.size, [10.0, 14.0 * 0.6]);
        assert_eq!(cell.origin, [-3.0, -5.0 * 0.6]);
        // At least two units of field on every side of the ink.
        assert!(-cell.origin[0] >= 2.0 && -cell.origin[1] >= 2.0);
    }

    #[test]
    fn a_square_has_a_signed_field() {
        let atlas = build(&square([1.0, 1.0]));
        let cell = atlas.cells[usize::from(b'#')].unwrap();
        let [_, _, w, h] = cell.rect;
        let (w, h) = (w as usize, h as usize);
        let pad = 3.0f64;
        let unit = 1.0 / UPSAMPLE as f64;
        for y in 0..h {
            for x in 0..w {
                // The sample centre in units, relative to the ink's top-left.
                let ux = (x as f64 + 0.5) * unit - pad;
                let uy = (y as f64 + 0.5) * unit - pad;
                let d = f64::from(at(&atlas, &cell, x, y));
                let inside = (0.0..4.0).contains(&ux) && (0.0..4.0).contains(&uy);
                if inside {
                    // Catmull–Rom rounds the corners (a separable product of two
                    // edge ramps falls below 0.5 there): within a unit of a corner the
                    // nearest edge is not the field's.
                    let ex = ux.min(4.0 - ux);
                    let ey = uy.min(4.0 - uy);
                    let edge = ex.min(ey);
                    if ex.max(ey) < 1.0 {
                        // Rounded, but never by more than 0.2 (measured worst: +0.177).
                        assert!(
                            -edge - 1.0 / 16.0 <= d && d <= -edge + 0.2,
                            "({x}, {y}) near a corner: {d} vs −{edge}"
                        );
                        continue;
                    }
                    assert!((d + edge).abs() <= 1.0 / 16.0, "({x}, {y}): {d} vs −{edge}");
                } else {
                    let dx = (-ux).max(ux - 4.0).max(0.0);
                    let dy = (-uy).max(uy - 4.0).max(0.0);
                    let out = (dx * dx + dy * dy).sqrt();
                    assert!(d > 0.0, "({x}, {y}) is outside: {d}");
                    if out >= 3.0 {
                        assert_eq!(d, 2.0, "({x}, {y}) is {out} out");
                    }
                }
            }
        }
        // The cell's edges are three units out: the field is clamped there.
        assert_eq!(at(&atlas, &cell, 0, 0), 2.0);
        assert_eq!(at(&atlas, &cell, w - 1, h / 2), 2.0);
    }

    #[test]
    fn texels_are_f16_bits() {
        for i in -2000..=2000 {
            let v = i as f32 / 1000.0;
            let back = f16_to_f32(f32_to_f16(v));
            assert!((back - v).abs() <= 1e-3, "{v} → {back}");
        }
        assert_eq!(f32_to_f16(0.0), 0x0000);
        assert_eq!(f32_to_f16(1.0), 0x3c00);
        assert_eq!(f32_to_f16(2.0), 0x4000);
        assert_eq!(f32_to_f16(-2.0), 0xc000);
        assert_eq!(f32_to_f16(0.5), 0x3800);
        assert_eq!(f32_to_f16(65504.0), 0x7bff);
        assert_eq!(f32_to_f16(1e6), 0x7c00);
        assert_eq!(f16_to_f32(0x0001), 2f32.powi(-24));
        assert_eq!(f32_to_f16(2f32.powi(-24)), 0x0001);
        // The atlas's texels decode to the field's own range.
        let atlas = build(&square([1.0, 0.6]));
        assert!(
            atlas
                .texels
                .iter()
                .all(|&t| (-2.0..=2.0).contains(&f16_to_f32(t)))
        );
    }

    #[test]
    fn cells_do_not_overlap() {
        // Enough glyphs of varied sizes to need several shelves.
        let glyphs: Vec<Glyph> = (0..60u8)
            .map(|i| {
                let (width, rows) = (1 + usize::from(i % 23), 3 + usize::from(i % 7));
                Glyph {
                    ch: i,
                    width,
                    rows,
                    coverage: (0..width * rows).map(|k| (k % 4) as f32 / 3.0).collect(),
                }
            })
            .collect();
        let atlas = build(&Font {
            pixel: [1.0, 0.6],
            glyphs,
        });
        let cells: Vec<Cell> = atlas.cells.iter().flatten().copied().collect();
        assert_eq!(cells.len(), 60);
        assert!(atlas.width <= MAX_ATLAS_WIDTH);
        assert!(cells.iter().any(|c| c.rect[1] > 0), "more than one shelf");
        for (i, a) in cells.iter().enumerate() {
            let [ax, ay, aw, ah] = a.rect;
            assert!(ax + aw <= atlas.width && ay + ah <= atlas.height);
            for b in &cells[i + 1..] {
                let [bx, by, bw, bh] = b.rect;
                // One texel apart: the rects grown by one still do not overlap.
                let apart = ax + aw < bx || bx + bw < ax || ay + ah < by || by + bh < ay;
                assert!(apart, "{:?} and {:?} touch", a.rect, b.rect);
            }
        }
        assert_eq!(
            atlas.texels.len(),
            atlas.width as usize * atlas.height as usize
        );
    }

    #[test]
    fn a_full_square_keeps_its_area() {
        let stats = mask_stats(&square([1.0, 0.6]));
        assert_eq!(stats.cells, 16);
        assert_eq!(stats.cells_within_third, 16);
        assert!((stats.area_ratio - 1.0).abs() < 0.05, "{stats:?}");
    }
}

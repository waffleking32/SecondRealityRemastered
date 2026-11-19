//! The shared glyph distance-field builder (ALKU spec
//! `docs/superpowers/specs/2026-11-02-remastered-alku-design.md` §4.7.1, ruling AK6, the
//! controller's CS3 ruling: one builder for ALKU, CRED and ENDSCRL; and round 3's ruling
//! R3-T1 in `docs/superpowers/rulings/2026-11-19-review-round3.md`).
//!
//! A part hands over its glyphs as coverage bitmaps ([`Glyph`], 0–1 per font pixel) in a
//! [`Font`] whose `pixel` is one font pixel's size in the part's own units. [`build`] turns
//! them into one signed-distance [`Atlas`]:
//!
//! 1. each bitmap is padded with zero coverage by [`pad`] source pixels a side, so at least
//!    [`FIELD_RANGE`] units of field surround the ink;
//! 2. its ink (the pixels of coverage at least [`INK`]) is traced to closed outlines of
//!    straight lines and round fillets ([`outline`]): flat sides stay on the pixels' edges,
//!    staircases become the lines through their steps' middles, gentle bends become curves
//!    and sharp ones stay corners;
//! 3. the outline is sampled [`UPSAMPLE`]× per source pixel in each axis, at the sample
//!    centres `(j + 0.5)/8` source pixels: inside by the non-zero winding rule;
//! 4. each sample's signed distance to the outline is exact (negative inside), in units,
//!    clamped to ±[`FIELD_RANGE`];
//! 5. the cells are shelf-packed in input order, one texel apart, as `R16Float` bits.
//!
//! The field is a true distance to a smooth outline, so one bilinear sample of it gives the
//! edge to well under a screen pixel at any size: the parts draw it with a one-pixel ramp
//! and nothing else. (Before round 3 the outline was a Catmull–Rom upsampling of the
//! coverage thresholded at ½: its ringing swelled every stroke end and its iso-line
//! followed the pixel art's notches and grey levels, so the letters' edges waved.)
//!
//! [`mask_stats`] measures steps 2–3 against the coverage: the parts' tests use it.
//!
//! The crate is GPU-free and has no dependencies beyond `srr-gpu`'s f16 helpers.

pub mod outline;

/// The upsampling factor in each axis.
pub const UPSAMPLE: usize = 8;
/// A source pixel of at least this coverage is ink. Ink is a pixel the art draws more
/// than faintly: ALKU's level 2 (30/63 = 0.476), CRED's 4/9 and up, ENDSCRL's 2/3 and up;
/// not ALKU's 10/63, CRED's 3/9 or ENDSCRL's 1/3. At ½ CRED's 4/9 would be out, and the
/// one-pixel 4/9 slit that opens the counter of its A would be cut as a black notch. The
/// lines' grey-level shift ([`outline`]) then puts every edge back where the coverage says.
pub const INK: f64 = 0.4;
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

impl Atlas {
    /// The field of `ch` at `at` units from its ink's top-left, sampled as the GPU's linear
    /// sampler does (bilinear between texel centres, clamped to the cell); `None` for a
    /// character without a cell.
    pub fn field_at(&self, ch: u8, at: [f32; 2]) -> Option<f32> {
        let cell = self.cells[usize::from(ch)]?;
        let [cx, cy, w, h] = cell.rect;
        let t = |i: usize| -> f32 {
            let (u, v) = ((at[i] - cell.origin[i]) / cell.size[i], [w, h][i] as f32);
            (u * v - 0.5).clamp(0.0, v - 1.0)
        };
        let (tx, ty) = (t(0), t(1));
        let (x0, y0) = (tx.floor() as u32, ty.floor() as u32);
        let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
        let (fx, fy) = (tx - x0 as f32, ty - y0 as f32);
        let texel =
            |x: u32, y: u32| f16_to_f32(self.texels[((cy + y) * self.width + cx + x) as usize]);
        let top = texel(x0, y0) * (1.0 - fx) + texel(x1, y0) * fx;
        let bottom = texel(x0, y1) * (1.0 - fx) + texel(x1, y1) * fx;
        Some(top * (1.0 - fy) + bottom * fy)
    }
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

/// A glyph's traced shape sampled over its padded extent at [`UPSAMPLE`]× per axis: which
/// sample centres are ink, and each one's signed distance to the outline.
struct Mask {
    pad: [usize; 2],
    width: usize,
    height: usize,
    inside: Vec<bool>,
    field: Vec<f32>,
}

/// The distance from `p` to the segment `a`–`b`, squared.
fn segment_distance2(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (ex, ey) = (b[0] - a[0], b[1] - a[1]);
    let (px, py) = (p[0] - a[0], p[1] - a[1]);
    let len2 = ex * ex + ey * ey;
    let t = if len2 > 0.0 {
        ((px * ex + py * ey) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (dx, dy) = (px - t * ex, py - t * ey);
    dx * dx + dy * dy
}

/// Steps 1–3: pad, trace the ink ([`outline`]), and sample the outline: inside by the
/// non-zero winding rule, the exact distance to the nearest edge, clamped to
/// ±[`FIELD_RANGE`].
fn mask(glyph: &Glyph, pad: [usize; 2], pixel: [f32; 2]) -> Mask {
    assert_eq!(
        glyph.coverage.len(),
        glyph.width * glyph.rows,
        "glyph {:#04x}: coverage is not width × rows",
        glyph.ch
    );
    let cover = |x: i32, y: i32| {
        if x >= 0 && y >= 0 && (x as usize) < glyph.width && (y as usize) < glyph.rows {
            f64::from(glyph.coverage[y as usize * glyph.width + x as usize])
        } else {
            0.0
        }
    };
    let unit = [f64::from(pixel[0]), f64::from(pixel[1])];
    let polys = outline::polygons(&cover, INK, glyph.width as i32, glyph.rows as i32, unit);
    let (width, height) = (
        (glyph.width + 2 * pad[0]) * UPSAMPLE,
        (glyph.rows + 2 * pad[1]) * UPSAMPLE,
    );
    // Sample centres in units, relative to the ink's top-left.
    let at =
        |j: usize, pad: usize, unit: f64| ((j as f64 + 0.5) / UPSAMPLE as f64 - pad as f64) * unit;
    let xs: Vec<f64> = (0..width).map(|j| at(j, pad[0], unit[0])).collect();
    let ys: Vec<f64> = (0..height).map(|i| at(i, pad[1], unit[1])).collect();
    let edges: Vec<([f64; 2], [f64; 2])> = polys
        .iter()
        .flat_map(|p| (0..p.len()).map(move |i| (p[i], p[(i + 1) % p.len()])))
        .collect();
    // Inside: per sample row, the edges' crossings and their winding.
    let mut inside = vec![false; width * height];
    let mut crossings: Vec<(f64, i32)> = Vec::new();
    for (i, &y) in ys.iter().enumerate() {
        crossings.clear();
        for &(a, b) in &edges {
            let (lo, hi, w) = if a[1] < b[1] { (a, b, 1) } else { (b, a, -1) };
            if lo[1] <= y && y < hi[1] {
                let x = lo[0] + (y - lo[1]) / (hi[1] - lo[1]) * (hi[0] - lo[0]);
                crossings.push((x, w));
            }
        }
        crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut winding, mut c) = (0, 0);
        for (j, &x) in xs.iter().enumerate() {
            while c < crossings.len() && crossings[c].0 <= x {
                winding += crossings[c].1;
                c += 1;
            }
            inside[i * width + j] = winding != 0;
        }
    }
    // Distance: the edges bucketed into one-unit cells, each edge in every cell within
    // FIELD_RANGE of its bounding box.
    let range = f64::from(FIELD_RANGE);
    let (x0, y0) = (xs[0], ys[0]);
    let (bw, bh) = (
        ((xs[width - 1] - x0) as usize) + 1,
        ((ys[height - 1] - y0) as usize) + 1,
    );
    let mut buckets: Vec<Vec<usize>> = vec![Vec::new(); bw * bh];
    let cell = |v: f64, origin: f64, n: usize| ((v - origin).floor().max(0.0) as usize).min(n - 1);
    for (k, &(a, b)) in edges.iter().enumerate() {
        let (cx0, cx1) = (
            cell(a[0].min(b[0]) - range, x0, bw),
            cell(a[0].max(b[0]) + range, x0, bw),
        );
        let (cy0, cy1) = (
            cell(a[1].min(b[1]) - range, y0, bh),
            cell(a[1].max(b[1]) + range, y0, bh),
        );
        for cy in cy0..=cy1 {
            for cx in cx0..=cx1 {
                buckets[cy * bw + cx].push(k);
            }
        }
    }
    let mut field = vec![FIELD_RANGE; width * height];
    for (i, &y) in ys.iter().enumerate() {
        for (j, &x) in xs.iter().enumerate() {
            let bucket = &buckets[cell(y, y0, bh) * bw + cell(x, x0, bw)];
            let d2 = bucket
                .iter()
                .map(|&k| segment_distance2([x, y], edges[k].0, edges[k].1))
                .fold(range * range, f64::min);
            let d = d2.sqrt().min(range);
            field[i * width + j] = (if inside[i * width + j] { -d } else { d }) as f32;
        }
    }
    Mask {
        pad,
        width,
        height,
        inside,
        field,
    }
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
        let mask = mask(glyph, pad, font.pixel);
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
        fields.push(([x, y, w, h], mask.field));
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
        let mask = mask(glyph, pad, font.pixel);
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

pub use srr_gpu::f16::{f16_to_f32, f32_to_f16};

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
                    // The traced square is the pixels' own square, corners and all: the
                    // field is the distance to its nearest side, to f16's precision.
                    let edge = ux.min(4.0 - ux).min(uy).min(4.0 - uy);
                    assert!((d + edge).abs() <= 2e-3, "({x}, {y}): {d} vs −{edge}");
                } else {
                    let dx = (-ux).max(ux - 4.0).max(0.0);
                    let dy = (-uy).max(uy - 4.0).max(0.0);
                    let out = (dx * dx + dy * dy).sqrt();
                    assert!(d > 0.0, "({x}, {y}) is outside: {d}");
                    if out < 2.0 {
                        assert!((d - out).abs() <= 2e-3, "({x}, {y}): {d} vs {out}");
                    }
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

    /// A straight anti-aliased edge lands where its grey says: a 6 × 6 block whose right
    /// column is 0.25 covered has its right side 0.25 past the full columns (x = 5.25), as
    /// a straight line.
    #[test]
    fn a_grey_edge_is_placed_by_its_coverage() {
        let coverage = (0..36)
            .map(|i| if i % 6 == 5 { 0.25 } else { 1.0 })
            .collect();
        // The grey column is not ink: below INK, it moves the edge out from x = 5.
        let atlas = build(&Font {
            pixel: [1.0, 1.0],
            glyphs: vec![Glyph {
                ch: b'#',
                width: 6,
                rows: 6,
                coverage,
            }],
        });
        for k in 0..=20 {
            let y = 1.5 + 3.0 * k as f32 / 20.0;
            // Bisect the field's zero along the row.
            let (mut lo, mut hi) = (4.0f32, 6.0f32);
            for _ in 0..30 {
                let mid = 0.5 * (lo + hi);
                if atlas.field_at(b'#', [mid, y]).unwrap() < 0.0 {
                    lo = mid
                } else {
                    hi = mid
                }
            }
            assert!((lo - 5.25).abs() < 0.01, "row {y}: the edge is at {lo}");
        }
    }

    #[test]
    fn texels_are_f16_bits() {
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

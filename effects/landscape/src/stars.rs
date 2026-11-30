//! Smooth's stars: sharp twinkling points instead of the picture's magnified
//! block pixels.
//!
//! The picture's stars are found in the source data once, at load
//! ([`find`]), taken out of the canvas smooth samples (each star texel gets
//! the sky beside it), and drawn by `landscape.wgsl`'s `landscape_stars_at`
//! as small round points where they were, twinkling gently on the landscape's
//! clock. Classic keeps the picture's own star pixels.
//!
//! **The detection rule**, on the canvas's sky grid: the [`EXTEND`] rows of
//! the star field above the band (`canvas::sky_index`) and the band's 150
//! rows, 640 columns, row 0 the canvas's top.
//!
//! 1. A *star texel* has a near-grey palette colour that is not dark: its
//!    channels lie within [`GREY_SPREAD`] of each other (6-bit) and the
//!    brightest is at least [`STAR_MIN`]. In `HOI.U` that is entries 1–11
//!    (the greys of the star field) and 48–52 (the stars dimmed by the
//!    horizon's glow), and no other entry the band uses: the rock (12–21) is
//!    blue, spread 4–11 or darker than 6/63, and the sky and its glow (22–47)
//!    are violet or blue, at most 3/63 bright where they are grey.
//! 2. Star texels group into 8-connected clusters.
//! 3. A cluster is a star when it has at most [`MAX_TEXELS`] texels and every
//!    texel around it (8-neighbourhood, inside the grid) is sky: the star
//!    field's [`SKY`], one of the glow's entries [`GLOW`], or black (entry 0:
//!    one texel of the glow, at (368, 88), between two stars). That keeps out
//!    anything touching the rock: three single texels sit right on the ridge
//!    (columns 282, 376 and 628) and stay picture detail. The band has no
//!    other lights, and the text is never part of the picture.
//! 4. The star field is made, not painted: each of its texels is a star of
//!    its own (`canvas::sky_index`), so a cluster there larger than
//!    [`MAX_TEXELS`] (two: 5 and 6 texels) is split into its texels.
//!
//! Each star is drawn at its cluster's centre (the mean of its texels'
//! centres), in the colour of its brightest texel through the landscape's own
//! palette (HOI's or PAM's grade) lifted toward white ([`lift`]), sized by
//! its brightness and its texel count ([`Star::size`]). The brightest few
//! ([`GLINT_ENERGY`]) get a four-point glint. [`near`] lists, for each
//! texel, the stars that can reach it, so the shader looks up one texel a
//! pixel.

use std::ops::RangeInclusive;

use srr_core::TICK_HZ;
use srr_gpu::srgb;

use crate::canvas::{EXTEND, SKY, lowbias32};
use crate::panorama::{BAND_ROWS, PALETTE_ENTRIES, Panorama, WIDTH};

/// The sky grid's rows: the star field and the band.
pub const ROWS: usize = EXTEND + BAND_ROWS;
/// A star texel's channels lie within this many 6-bit steps of each other.
pub const GREY_SPREAD: u8 = 3;
/// A star texel's brightest channel is at least this (6-bit).
pub const STAR_MIN: u8 = 6;
/// The most texels a star's cluster has.
pub const MAX_TEXELS: usize = 4;
/// The glow above the horizon: the band's sky entries besides [`SKY`].
pub const GLOW: RangeInclusive<u8> = 22..=46;
/// A star's energy (in white texels, [`Star::energy`]) from which it gets a
/// glint.
pub const GLINT_ENERGY: f32 = 1.3;

/// [`Star::size`] of the dimmest star, of a white texel, and at most.
pub const SIZE_DIM: f32 = 0.85;
pub const SIZE_WHITE: f32 = 1.35;
pub const SIZE_MAX: f32 = 1.45;
/// The lift of a star's peak toward white ([`lift`]): its linear luminance
/// L is drawn as L^LIFT.
pub const LIFT: f32 = 0.5;

/// The landscape clock (in ticks) at the start of each part over the canvas,
/// so the stars twinkle on through ALKU, U2A and PAM without a jump at either
/// hand-over: ALKU's frame holds from its tick 5549 and U2A's first frame is
/// that frame; U2A holds from its tick 1551 and PAM's hold is that frame.
pub const ALKU_CLOCK: f64 = 0.0;
pub const U2A_CLOCK: f64 = 5549.0;
pub const PAM_CLOCK: f64 = 5549.0 + 1551.0;

/// One star.
#[derive(Clone, Debug, PartialEq)]
pub struct Star {
    /// Its index in [`Sky::stars`].
    pub id: u32,
    /// Its centre on the 1× canvas: column position (column c spans
    /// [c, c + 1)) and row position, row 0 the canvas's top (the band's row
    /// 0 is canvas row [`EXTEND`]).
    pub x: f32,
    pub y: f32,
    /// The palette entry of its brightest texel (the first, row-major, on a
    /// tie).
    pub peak: u8,
    /// Its texels (column, canvas row), row-major.
    pub texels: Vec<(u16, u16)>,
    /// Its light in white texels: the sum of its texels' linear luminance
    /// over entry 3's (63, 63, 63), in the detecting palette.
    pub energy: f32,
    /// The luminance of its peak entry, linear, 0-1, in the detecting palette.
    pub peak_luminance: f32,
}

impl Star {
    /// Its size relative to the frame's star size: brighter and larger
    /// clusters are a little larger, from [`SIZE_DIM`] (the dimmest) through
    /// [`SIZE_WHITE`] (a white texel) to at most [`SIZE_MAX`].
    pub fn size(&self) -> f32 {
        let spread = (self.energy / self.peak_luminance.max(1e-6)).max(1.0);
        ((SIZE_DIM + (SIZE_WHITE - SIZE_DIM) * self.peak_luminance.sqrt()) * spread.powf(0.25))
            .min(SIZE_MAX)
    }

    /// Whether it gets the faint four-point glint.
    pub fn glint(&self) -> bool {
        self.energy >= GLINT_ENERGY
    }

    /// Its twinkle: (rate in cycles a tick, phase in cycles, depth). From a
    /// hash of its index: 0.5–3 Hz, any phase, 20–40% deep. The brightness
    /// is `1 − ½·depth·sin 2π(rate·clock + phase)`: about 1, as bright on
    /// average as without the twinkle, never off.
    pub fn twinkle(&self) -> (f32, f32, f32) {
        let u = |k: u32| {
            f64::from(lowbias32(
                self.id.wrapping_mul(3).wrapping_add(k) ^ 0x5bd1_e995,
            )) / 4_294_967_296.0
        };
        let hz = 0.5 + 2.5 * u(0);
        (
            (hz / TICK_HZ) as f32,
            u(1) as f32,
            (0.2 + 0.2 * u(2)) as f32,
        )
    }
}

/// The stars and the sky grid without them.
#[derive(Clone, Debug, PartialEq)]
pub struct Sky {
    pub stars: Vec<Star>,
    /// The sky grid's indices ([`WIDTH`] × [`ROWS`], row-major) with every
    /// star texel set to the nearest texel in its row that is not one (the
    /// left one on a tie): the star field above, the band below.
    pub indices: Vec<u8>,
}

impl Sky {
    /// The band's rows of [`Sky::indices`]: the panorama without its stars.
    pub fn band(&self) -> &[u8] {
        &self.indices[EXTEND * WIDTH..]
    }

    /// The star field's rows of [`Sky::indices`].
    pub fn field(&self) -> &[u8] {
        &self.indices[..EXTEND * WIDTH]
    }
}

/// A star's peak colour (linear) as it is drawn: `c`, its colour through
/// the landscape's palette, times the gain that lifts its luminance L in the
/// detecting palette ([`Star::peak_luminance`]) to L^[`LIFT`], none of the
/// channels past 1 (the hue kept). A small point carries far less light
/// than the 12 × 14 px block a texel is at 4K, and the dim grey stars would
/// vanish; the lift keeps them in the sky and in their order of brightness
/// (it is monotonic, and white stays white). The gain comes from the
/// detecting palette so a grade (PAM's) dims the stars as it dims the
/// picture's.
pub fn lift(c: [f32; 3], l: f32) -> [f32; 3] {
    let top = c[0].max(c[1]).max(c[2]);
    if l <= 0.0 || top <= 0.0 {
        return c;
    }
    let k = l.powf(LIFT - 1.0).min(1.0 / top);
    c.map(|v| v * k)
}

/// Rule 1 on a 6-bit colour.
pub fn is_star_colour(c: [u8; 3]) -> bool {
    let (lo, hi) = (c.iter().min().unwrap(), c.iter().max().unwrap());
    hi - lo <= GREY_SPREAD && *hi >= STAR_MIN
}

fn luminance(c: [u8; 3]) -> f32 {
    let [r, g, b] = c.map(|v| srgb::decode(f32::from(v) / 63.0));
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// The stars of the sky grid made of `field` ([`EXTEND`] rows of star
/// indices, `canvas::sky_index`) above `panorama`'s band, by the module's
/// rule, through `panorama`'s palette.
pub fn find(field: &[u8], panorama: &Panorama) -> Sky {
    assert_eq!(field.len(), WIDTH * EXTEND, "the star field's size");
    let mut grid = field.to_vec();
    grid.extend_from_slice(&panorama.pixels);
    assert_eq!(grid.len(), WIDTH * ROWS);
    let palette = &panorama.palette;
    let star_entry: [bool; PALETTE_ENTRIES] = std::array::from_fn(|e| is_star_colour(palette[e]));
    let candidate = |i: u8| star_entry[usize::from(i) % PALETTE_ENTRIES];
    let is_sky = |i: u8| i == SKY || i == 0 || GLOW.contains(&i);
    let white = luminance([63, 63, 63]);

    let mut seen = vec![false; grid.len()];
    let mut stars = Vec::new();
    for start in 0..grid.len() {
        if seen[start] || !candidate(grid[start]) {
            continue;
        }
        // The cluster, by flood fill.
        seen[start] = true;
        let mut todo = vec![start];
        let mut cluster = Vec::new();
        while let Some(i) = todo.pop() {
            cluster.push(i);
            let (x, y) = ((i % WIDTH) as i64, (i / WIDTH) as i64);
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let (nx, ny) = (x + dx, y + dy);
                    if nx < 0 || ny < 0 || nx >= WIDTH as i64 || ny >= ROWS as i64 {
                        continue;
                    }
                    let n = ny as usize * WIDTH + nx as usize;
                    if !seen[n] && candidate(grid[n]) {
                        seen[n] = true;
                        todo.push(n);
                    }
                }
            }
        }
        cluster.sort_unstable();
        let groups: Vec<Vec<usize>> = if cluster.len() <= MAX_TEXELS {
            vec![cluster]
        } else if cluster.iter().all(|&i| i < EXTEND * WIDTH) {
            cluster.iter().map(|&i| vec![i]).collect()
        } else {
            continue;
        };
        for cluster in groups {
            let surrounded = cluster.iter().all(|&i| {
                let (x, y) = ((i % WIDTH) as i64, (i / WIDTH) as i64);
                (-1..=1).all(|dy| {
                    (-1..=1).all(|dx| {
                        let (nx, ny) = (x + dx, y + dy);
                        if nx < 0 || ny < 0 || nx >= WIDTH as i64 || ny >= ROWS as i64 {
                            return true;
                        }
                        let v = grid[ny as usize * WIDTH + nx as usize];
                        candidate(v) || is_sky(v)
                    })
                })
            });
            if !surrounded {
                continue;
            }
            let n = cluster.len() as f32;
            let x = cluster
                .iter()
                .map(|&i| (i % WIDTH) as f32 + 0.5)
                .sum::<f32>()
                / n;
            let y = cluster
                .iter()
                .map(|&i| (i / WIDTH) as f32 + 0.5)
                .sum::<f32>()
                / n;
            let lum = |i: usize| luminance(palette[usize::from(grid[i]) % PALETTE_ENTRIES]);
            let peak_at =
                cluster.iter().copied().fold(
                    cluster[0],
                    |best, i| if lum(i) > lum(best) { i } else { best },
                );
            stars.push(Star {
                id: stars.len() as u32,
                x,
                y,
                peak: grid[peak_at],
                texels: cluster
                    .iter()
                    .map(|&i| ((i % WIDTH) as u16, (i / WIDTH) as u16))
                    .collect(),
                energy: cluster.iter().map(|&i| lum(i)).sum::<f32>() / white,
                peak_luminance: lum(peak_at) / white,
            });
        }
    }

    // Take them out: each texel gets the nearest non-star texel of its row.
    let mut is_star = vec![false; grid.len()];
    for s in &stars {
        for &(x, y) in &s.texels {
            is_star[usize::from(y) * WIDTH + usize::from(x)] = true;
        }
    }
    let mut indices = grid.clone();
    for s in &stars {
        for &(x, y) in &s.texels {
            let (x, row) = (usize::from(x), usize::from(y) * WIDTH);
            let fill = nearest_unmarked(&is_star[row..row + WIDTH], x).expect("a row with sky");
            indices[row + x] = grid[row + fill];
        }
    }
    Sky { stars, indices }
}

/// The nearest index of `marked_row` to `x` that is not marked, the left one
/// on a tie: where a star texel takes its fill from.
pub fn nearest_unmarked(marked_row: &[bool], x: usize) -> Option<usize> {
    (1..marked_row.len()).find_map(|d| {
        let left = x.checked_sub(d).filter(|&l| !marked_row[l]);
        let right = Some(x + d).filter(|&r| r < marked_row.len() && !marked_row[r]);
        left.or(right)
    })
}

/// How far the near lists ([`near`]) reach from a texel: in reference units
/// across and canvas rows down (1.2 units a row). `landscape.wgsl`'s largest
/// reach, `LANDSCAPE_STAR_MAX_REACH`, is [`NEAR_ACROSS`].
pub const NEAR_ACROSS: f32 = 3.0;
pub const NEAR_DOWN: f32 = 2.5;
/// A near entry's flags: the star's image mirrored about the panorama's left
/// end (at −x) or its right end (at 1280 − x). The rest is the star's index.
pub const NEAR_LEFT: u32 = 1 << 31;
pub const NEAR_RIGHT: u32 = 1 << 30;
/// The low bits of a near map texel that count its entries; the rest is the
/// offset of its first.
pub const NEAR_COUNT_BITS: u32 = 6;

/// The stars near each texel of the sky grid, for `landscape_stars_at`: one
/// lookup a pixel, then only the stars that can reach it, instead of a
/// window of texels around it.
#[derive(Clone, Debug, PartialEq)]
pub struct Near {
    /// [`WIDTH`] × [`ROWS`], row-major: `offset << NEAR_COUNT_BITS | count`
    /// into [`Near::entries`].
    pub map: Vec<u32>,
    /// Star indices with [`NEAR_LEFT`] / [`NEAR_RIGHT`] for a mirrored image.
    pub entries: Vec<u32>,
}

/// For each texel (c, r) of the sky grid, every image of a star (the canvas
/// mirrors past the panorama's ends, so a star at x has images at −x and
/// 1280 − x) whose centre lies within [`NEAR_ACROSS`] of [c, c + 1] across
/// and [`NEAR_DOWN`] of [r, r + 1] down, in the order of the stars.
pub fn near(stars: &[Star]) -> Near {
    let mut lists = vec![Vec::new(); WIDTH * ROWS];
    let w = WIDTH as f32;
    for s in stars {
        let images = [(s.x, 0), (-s.x, NEAR_LEFT), (2.0 * w - s.x, NEAR_RIGHT)];
        let rows = (s.y - NEAR_DOWN - 1.0).floor().max(0.0) as usize
            ..=((s.y + NEAR_DOWN).floor() as usize).min(ROWS - 1);
        for (x, flag) in images {
            if x + NEAR_ACROSS < 0.0 || x - NEAR_ACROSS > w {
                continue;
            }
            let cols = (x - NEAR_ACROSS - 1.0).floor().max(0.0) as usize
                ..=((x + NEAR_ACROSS).floor().max(0.0) as usize).min(WIDTH - 1);
            for r in rows.clone() {
                if interval_distance(s.y, r as f32) > NEAR_DOWN {
                    continue;
                }
                for c in cols.clone() {
                    if interval_distance(x, c as f32) <= NEAR_ACROSS {
                        lists[r * WIDTH + c].push(s.id | flag);
                    }
                }
            }
        }
    }
    let mut map = Vec::with_capacity(lists.len());
    let mut entries = Vec::new();
    for list in lists {
        let (offset, count) = (entries.len() as u32, list.len() as u32);
        assert!(count < 1 << NEAR_COUNT_BITS, "{count} stars near a texel");
        assert!(offset < 1 << (32 - NEAR_COUNT_BITS), "the near entries");
        map.push(offset << NEAR_COUNT_BITS | count);
        entries.extend(list);
    }
    Near { map, entries }
}

/// The distance from `v` to the interval [a, a + 1].
fn interval_distance(v: f32, a: f32) -> f32 {
    (a - v).max(v - (a + 1.0)).max(0.0)
}

/// Every on-screen copy of each star's centre, in output pixels (x right, y
/// down, pixel (i, j) spans [i, i + 1) × [j, j + 1)), for a view `xform`
/// (`band_transform`'s) on a `w` × `h` target panned by `pan` columns (the
/// view position u is panorama column u + `pan`). The canvas mirrors past
/// the panorama's ends, so a star has a copy at every X ≡ ±x (mod 1280).
/// Copies up to 8 pixels outside the frame are included: their light reaches
/// in. For tests: where a star is drawn. `(id, x, y)`.
pub fn on_screen(
    stars: &[Star],
    xform: [f32; 4],
    w: u32,
    h: u32,
    pan: f32,
) -> Vec<(u32, f32, f32)> {
    let to_px = |u: f32, v: f32| {
        let (nx, ny) = (xform[0] * u + xform[2], xform[1] * v + xform[3]);
        ((nx + 1.0) * 0.5 * w as f32, (1.0 - ny) * 0.5 * h as f32)
    };
    let (u0, u1) = {
        let a = (-1.0 - xform[2]) / xform[0];
        let b = (1.0 - xform[2]) / xform[0];
        (a.min(b) + pan, a.max(b) + pan)
    };
    let mut out = Vec::new();
    for s in stars {
        let first = ((u0 - 1280.0) / 1280.0).floor() as i64;
        let last = ((u1 + 1280.0) / 1280.0).ceil() as i64;
        for k in first..=last {
            for x in [s.x, -s.x] {
                let px = x + 1280.0 * k as f32;
                if px < u0 - 16.0 || px > u1 + 16.0 {
                    continue;
                }
                let (sx, sy) = to_px(px - pan, 1.2 * (s.y - EXTEND as f32));
                let m = 8.0;
                if sx >= -m && sy >= -m && sx < w as f32 + m && sy < h as f32 + m {
                    out.push((s.id, sx, sy));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas;

    fn sky() -> (Panorama, Vec<u8>, Sky) {
        let p = Panorama::decode().unwrap();
        let c = canvas::build(&p);
        (p, c.sky.clone(), c.smooth)
    }

    #[test]
    fn the_stars_are_found() {
        let (p, field, sky) = sky();
        let band: Vec<&Star> = sky.stars.iter().filter(|s| s.y >= EXTEND as f32).collect();
        let above = sky.stars.len() - band.len();
        let glints = sky.stars.iter().filter(|s| s.glint()).count();
        let sizes: Vec<usize> = (1..=MAX_TEXELS)
            .map(|n| sky.stars.iter().filter(|s| s.texels.len() == n).count())
            .collect();
        eprintln!(
            "{} stars: {} in the band, {above} in the star field, {glints} with a glint; by texels {sizes:?}",
            sky.stars.len(),
            band.len()
        );
        assert_eq!(band.len(), 1131);
        // 5441 clusters, and the 11 texels of the two split ones.
        assert_eq!(above, 5441 + 11);
        assert_eq!(glints, 11);
        // The band's star texels: all but the three on the ridge.
        let texels: usize = band.iter().map(|s| s.texels.len()).sum();
        assert_eq!(texels, 1244 - 3);
        // Every star texel of the field is in a star: no cluster there is too big.
        let field_texels = field.iter().filter(|&&i| i != SKY).count();
        let found: usize = sky
            .stars
            .iter()
            .filter(|s| s.y < EXTEND as f32)
            .map(|s| s.texels.len())
            .sum();
        assert_eq!(found, field_texels);
        // Known stars: a single white texel, a pair, and the 4-texel trail.
        let at = |x: f32, y: f32| {
            sky.stars
                .iter()
                .find(|s| (s.x - x).abs() < 1e-4 && (s.y - y).abs() < 1e-4)
                .unwrap_or_else(|| panic!("no star at ({x}, {y})"))
        };
        let pair = at(240.0, 400.0 + 55.5);
        assert_eq!(pair.texels, vec![(239, 455), (240, 455)]);
        assert_eq!(pair.peak, 3);
        let trail = at(405.0, 400.0 + 27.75);
        assert_eq!(trail.texels.len(), 4);
        assert_eq!(trail.peak, 3);
        // Not stars: the three texels on the ridge, and nothing of the rock.
        for (x, y) in [(628usize, 65usize), (376, 93), (282, 98)] {
            assert!(is_star_colour(p.palette[usize::from(p.at(x, y))]));
            assert!(
                !sky.stars
                    .iter()
                    .any(|s| s.texels.contains(&(x as u16, (y + EXTEND) as u16))),
                "({x}, {y}) on the ridge"
            );
            assert_eq!(sky.band()[y * WIDTH + x], p.at(x, y), "kept");
        }
        for s in &sky.stars {
            for &(x, y) in &s.texels {
                let i = usize::from(y) * WIDTH + usize::from(x);
                let v = sky.indices[i];
                assert!(
                    v == SKY || GLOW.contains(&v),
                    "({x}, {y}) is filled with {v}"
                );
            }
        }
        // Rule 1 holds for exactly entries 1-11 and 48-52 of the band's.
        let used: std::collections::BTreeSet<u8> = p.pixels.iter().copied().collect();
        let star_entries: Vec<u8> = used
            .iter()
            .copied()
            .filter(|&e| is_star_colour(p.palette[usize::from(e)]))
            .collect();
        assert_eq!(star_entries, (1..=11).chain(48..=52).collect::<Vec<u8>>());
        // One star a texel.
        let cells: std::collections::HashSet<_> = sky
            .stars
            .iter()
            .map(|s| (s.x.floor() as usize, s.y.floor() as usize))
            .collect();
        assert_eq!(cells.len(), sky.stars.len());
    }

    #[test]
    fn the_twinkle_is_gentle_and_varied() {
        let (_, _, sky) = sky();
        let mut rates = Vec::new();
        for s in &sky.stars {
            let (rate, phase, depth) = s.twinkle();
            let hz = f64::from(rate) * TICK_HZ;
            assert!((0.5..=3.0).contains(&hz), "{hz}");
            assert!((0.0..1.0).contains(&phase));
            assert!((0.2..=0.4).contains(&depth));
            rates.push(hz);
        }
        let mean = rates.iter().sum::<f64>() / rates.len() as f64;
        assert!((mean - 1.75).abs() < 0.1, "mean rate {mean}");
        assert_ne!(sky.stars[0].twinkle(), sky.stars[1].twinkle());
    }

    /// The near lists hold, for every texel, exactly the star images within
    /// the reach of some point of it, and each list is short.
    #[test]
    fn the_near_lists_hold_the_stars_in_reach() {
        let (_, _, sky) = sky();
        let near = near(&sky.stars);
        let counts: Vec<u32> = near
            .map
            .iter()
            .map(|m| m & ((1 << NEAR_COUNT_BITS) - 1))
            .collect();
        let most = *counts.iter().max().unwrap();
        let mean = counts.iter().map(|&c| f64::from(c)).sum::<f64>() / counts.len() as f64;
        eprintln!(
            "near: {} entries, at most {most} a texel, {mean:.2} on average",
            near.entries.len()
        );
        assert!(most <= 12, "{most}");
        // Brute force over a few texels, the ends among them.
        for (c, r) in [
            (0usize, 10usize),
            (1, 300),
            (320, 200),
            (638, 50),
            (639, 549),
            (100, 0),
            (500, 420),
        ] {
            let m = near.map[r * WIDTH + c];
            let (o, n) = (
                (m >> NEAR_COUNT_BITS) as usize,
                (m & ((1 << NEAR_COUNT_BITS) - 1)) as usize,
            );
            let got: Vec<u32> = near.entries[o..o + n].to_vec();
            let mut want = Vec::new();
            for s in &sky.stars {
                for (x, flag) in [(s.x, 0), (-s.x, NEAR_LEFT), (1280.0 - s.x, NEAR_RIGHT)] {
                    if interval_distance(x, c as f32) <= NEAR_ACROSS
                        && interval_distance(s.y, r as f32) <= NEAR_DOWN
                    {
                        want.push(s.id | flag);
                    }
                }
            }
            assert_eq!(got, want, "texel ({c}, {r})");
        }
    }
}

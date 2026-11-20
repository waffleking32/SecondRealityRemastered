//! Smooth's continuous palette, strip coordinate and sky level (spec §4.5,
//! §4.6, §4.7; ruling MS5).
//!
//! The palette is classic's (adapted from the port's `ramp`, `black_bands`
//! and fades in `bins/secondreality/src/parts/mntscrl.rs`, via
//! [`crate::classic::palette`]) with continuous steps and no 62 shortfall.

use crate::classic::{FADE_OUT_TICK, FONT_OFFSET, RAMP_TICK, SCROLL_TICK, in_band};
use crate::data::{Data, HEIGHT, WIDTH};

/// The index from which the picture is leaves (below it, sky).
pub const LEAF_INDEX: u8 = 32;

/// The 6-bit palette at continuous tick τ (spec §4.7). τ is clamped to
/// [0, 2043] as classic's tick.
pub fn palette(data: &Data, tau: f64) -> [[f32; 3]; 256] {
    let tau = tau.clamp(0.0, crate::classic::LAST_TICK as f64);
    let fade_out = FADE_OUT_TICK as f64;
    std::array::from_fn(|e| {
        let target = data.pal[e].map(f64::from);
        let out = if tau >= fade_out {
            target.map(|c| (c - (tau - fade_out)).max(0.0))
        } else {
            let level = if in_band(e) {
                ((tau - RAMP_TICK as f64) / 2.0).clamp(0.0, 63.0)
            } else {
                (tau - 1.0).clamp(0.0, 63.0)
            };
            target.map(|c| c.min(level))
        };
        out.map(|c| c as f32)
    })
}

/// The fade of [`palette`] as three numbers, for replacement art (review
/// round 4): `[leaves, sky, sub]`, 6-bit units. A colour c of the leaves
/// (index ≥ 32) shows as `max(min(c, leaves) − sub, 0)` and one of the sky
/// (index < 32) as `max(min(c, sky) − sub, 0)`, per channel: the leaves from
/// tick 1, the sky from tick 137 at half speed, and from 1979 the common
/// fade-out, every channel one step a tick (`sub`) with both levels open.
pub fn group_fade(tau: f64) -> [f32; 3] {
    let tau = tau.clamp(0.0, crate::classic::LAST_TICK as f64);
    let fade_out = FADE_OUT_TICK as f64;
    if tau >= fade_out {
        return [63.0, 63.0, (tau - fade_out) as f32];
    }
    [
        (tau - 1.0).clamp(0.0, 63.0) as f32,
        ((tau - RAMP_TICK as f64) / 2.0).clamp(0.0, 63.0) as f32,
        0.0,
    ]
}

/// The picture index of a fringe pixel is its own index plus this: 160..=235,
/// past HILLBACK's highest index (126) and the band 128..=159 (ruling MS-F1).
pub const FRINGE_OFFSET: u8 = 128;

/// Whether HILLBACK's palette entry `e` is a blue leaf entry: a leaf index
/// whose blue is above its red and green (ruling MS-F1).
pub fn is_blue_leaf(data: &Data, e: u8) -> bool {
    let [r, g, b] = data.pal[usize::from(e)];
    e >= LEAF_INDEX && b > r.max(g)
}

/// The leaves' fringe (ruling MS-F1): per picture pixel, whether it is a blue
/// leaf pixel joined to the sky through blue leaf pixels (8-neighbours). These
/// are the artist's hand blends of a leaf's edge into the blue sky; the few
/// blue leaf pixels inside a leaf are not fringe.
pub fn fringe(data: &Data) -> Vec<bool> {
    let blue: Vec<bool> = data.bg.iter().map(|&e| is_blue_leaf(data, e)).collect();
    let neighbours = |p: usize| {
        let (x, y) = ((p % WIDTH) as i64, (p / WIDTH) as i64);
        (-1i64..=1)
            .flat_map(move |dy| (-1i64..=1).map(move |dx| (x + dx, y + dy)))
            .filter(move |&(xx, yy)| {
                (xx, yy) != (x, y)
                    && (0..WIDTH as i64).contains(&xx)
                    && (0..HEIGHT as i64).contains(&yy)
            })
            .map(|(xx, yy)| yy as usize * WIDTH + xx as usize)
    };
    let mut out = vec![false; WIDTH * HEIGHT];
    let mut queue = std::collections::VecDeque::new();
    for p in 0..WIDTH * HEIGHT {
        if blue[p] && neighbours(p).any(|q| data.bg[q] < LEAF_INDEX) {
            out[p] = true;
            queue.push_back(p);
        }
    }
    while let Some(p) = queue.pop_front() {
        for q in neighbours(p) {
            if blue[q] && !out[q] {
                out[q] = true;
                queue.push_back(q);
            }
        }
    }
    out
}

/// Smooth's picture indices (ruling MS-F1): HILLBACK's, each fringe pixel
/// moved up by [`FRINGE_OFFSET`], so [`picture_palette`] fades it with the
/// sky. Every moved index is still a leaf index for the mask.
pub fn picture_index(data: &Data) -> Vec<u8> {
    data.bg
        .iter()
        .zip(fringe(data))
        .map(|(&e, f)| if f { e + FRINGE_OFFSET } else { e })
        .collect()
}

/// The palette smooth decodes [`picture_index`] through at τ (ruling MS-F1):
/// [`palette`] for entries 0..=127; entry `e + 128` is entry e (a fringe
/// pixel's colour) faded as the sky is, so a fringe pixel never shows more
/// than the sky behind it shows: black until 137, then rising with the sky,
/// its own colour once the sky has reached it, and the common fade-out.
pub fn picture_palette(data: &Data, tau: f64) -> [[f32; 3]; 256] {
    let tau = tau.clamp(0.0, crate::classic::LAST_TICK as f64);
    let shown = palette(data, tau);
    let sky = if tau >= FADE_OUT_TICK as f64 {
        63.0
    } else {
        (((tau - RAMP_TICK as f64) / 2.0).clamp(0.0, 63.0)) as f32
    };
    std::array::from_fn(|e| {
        if e < usize::from(FRINGE_OFFSET) {
            shown[e]
        } else {
            shown[e - usize::from(FRINGE_OFFSET)].map(|c| c.min(sky))
        }
    })
}

/// The strip coordinate at surface column u and tick τ (spec §4.5):
/// `u + (τ − 136)/3 − 2/3 − 104`. At a whole tick and a list pixel's cell
/// centre, its floor is classic's strip column.
pub fn strip_coord(u: f64, tau: f64) -> f64 {
    u + (tau - SCROLL_TICK as f64) / 3.0 - 2.0 / 3.0 - FONT_OFFSET as f64
}

/// The sky level's diffusion stops when no leaf level moves by this much in
/// a step (ruling MS-M1).
pub const SKY_TOLERANCE: f32 = 1e-3;
/// A cap on the diffusion's steps, far above what convergence needs.
pub const SKY_MAX_ITERATIONS: usize = 20_000;

/// The sky level b̃ per picture pixel (spec §4.6, ruling MS-M1): the index on
/// sky pixels (index < 32); on leaf pixels the average of the surrounding
/// sky levels. Each leaf pixel starts from its nearest sky pixel's level (a
/// breadth-first fill over 4-neighbours), then Jacobi diffusion of the
/// in-picture 4-neighbours, the sky fixed, runs until the largest change in
/// a step is below [`SKY_TOLERANCE`] (at most [`SKY_MAX_ITERATIONS`] steps).
pub fn sky_level(data: &Data) -> Vec<f32> {
    fill_over_leaves(data, |p| f32::from(data.bg[p]))
}

/// A value per picture pixel that is `sky(p)` on the sky pixels (index < 32)
/// and, over the leaves, the converged average of the surrounding sky values:
/// [`sky_level`]'s construction for any value of the sky. The art recipe
/// (review round 4) fills each colour channel of the sky layer under the
/// leaves with it.
pub fn fill_over_leaves(data: &Data, sky_value: impl Fn(usize) -> f32) -> Vec<f32> {
    let sky = |p: usize| data.bg[p] < LEAF_INDEX;
    let neighbours = |p: usize| {
        let (x, y) = (p % WIDTH, p / WIDTH);
        [
            (x > 0).then(|| p - 1),
            (x + 1 < WIDTH).then(|| p + 1),
            (y > 0).then(|| p - WIDTH),
            (y + 1 < HEIGHT).then(|| p + WIDTH),
        ]
        .into_iter()
        .flatten()
    };

    // The nearest sky pixel's level, by a multi-source breadth-first fill.
    let mut level = vec![f32::NAN; WIDTH * HEIGHT];
    let mut queue = std::collections::VecDeque::new();
    for (p, l) in level.iter_mut().enumerate() {
        if sky(p) {
            *l = sky_value(p);
            queue.push_back(p);
        }
    }
    while let Some(p) = queue.pop_front() {
        for q in neighbours(p) {
            if level[q].is_nan() {
                level[q] = level[p];
                queue.push_back(q);
            }
        }
    }

    // Jacobi to convergence, the sky fixed. Each leaf's neighbours are
    // listed once, so a step is a flat loop.
    let leaves: Vec<(usize, [usize; 4], usize)> = (0..WIDTH * HEIGHT)
        .filter(|&p| !sky(p))
        .map(|p| {
            let mut nb = [p; 4];
            let mut n = 0;
            for q in neighbours(p) {
                nb[n] = q;
                n += 1;
            }
            (p, nb, n)
        })
        .collect();
    let mut next = level.clone();
    for _ in 0..SKY_MAX_ITERATIONS {
        let mut change = 0.0f32;
        for &(p, nb, n) in &leaves {
            let mut sum = 0.0f32;
            for &q in &nb[..n] {
                sum += level[q];
            }
            let v = sum / n as f32;
            change = change.max((v - level[p]).abs());
            next[p] = v;
        }
        std::mem::swap(&mut level, &mut next);
        if change < SKY_TOLERANCE {
            break;
        }
    }
    level
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classic;
    use std::sync::OnceLock;

    fn data() -> &'static Data {
        static DATA: OnceLock<Data> = OnceLock::new();
        DATA.get_or_init(|| Data::new().unwrap())
    }

    #[test]
    fn smooth_scroll_agrees_with_classic() {
        let data = data();
        for tick in [138i64, 500, 1881] {
            let n = tick - SCROLL_TICK;
            for (k, list) in data.lists.iter().enumerate() {
                let k = k as i64;
                if n < k {
                    continue;
                }
                for p in list {
                    let u = f64::from(p.col) + (2 - k) as f64 / 3.0 + 1.0 / 6.0;
                    let s = strip_coord(u, tick as f64).floor() as i64;
                    let want = i64::from(p.col) - FONT_OFFSET + (n - k).div_euclid(3);
                    assert_eq!(s, want, "tick {tick}, list {k}, {p:?}");
                }
            }
        }
    }

    #[test]
    fn smooth_palette_is_continuous() {
        let data = data();
        for t in [12i64, 200, 2010] {
            let c = classic::palette(data, t);
            let s = palette(data, t as f64);
            for e in 0..256 {
                for ch in 0..3 {
                    let d = (s[e][ch] - f32::from(c[e][ch])).abs();
                    assert!(d <= 1.0, "tick {t}, entry {e}: {:?} vs {:?}", s[e], c[e]);
                }
            }
        }
        let before = palette(data, 1978.999);
        let at = palette(data, 1979.0);
        for e in 0..256 {
            for ch in 0..3 {
                assert!((before[e][ch] - at[e][ch]).abs() <= 0.01, "entry {e}");
                assert_eq!(at[e][ch], f32::from(data.pal[e][ch]), "entry {e}");
            }
        }
        assert!(palette(data, 2043.0).iter().flatten().all(|&c| c == 0.0));
        // The full ramp: entry 151's blue reaches 63 before the cue.
        assert_eq!(palette(data, 1978.0)[151], [57.0, 54.0, 63.0]);
    }

    /// The art's fade (review round 4) is the palette's, entry by entry,
    /// for every picture index, through both fades and the fade-out.
    #[test]
    fn the_group_fade_is_the_palette() {
        let data = data();
        let mut tau = 0.0;
        while tau <= 2050.0 {
            let shown = palette(data, tau);
            let [leaves, sky, sub] = group_fade(tau);
            for (e, (target, shown)) in data.pal.iter().zip(&shown).enumerate().take(127) {
                let level = if e < usize::from(LEAF_INDEX) {
                    sky
                } else {
                    leaves
                };
                for (&c, &want) in target.iter().zip(shown) {
                    let got = (f32::from(c).min(level) - sub).max(0.0);
                    assert!(
                        (got - want).abs() < 1e-4,
                        "tau {tau} entry {e}: {got} vs {want}"
                    );
                }
            }
            tau += 0.75;
        }
    }

    #[test]
    fn the_fringe_fades_with_the_sky() {
        let data = data();
        let fringe = fringe(data);
        assert_eq!(fringe.iter().filter(|&&f| f).count(), 975);
        let index = picture_index(data);
        for (p, &e) in data.bg.iter().enumerate() {
            assert_eq!(
                fringe[p],
                is_blue_leaf(data, e) && index[p] == e + FRINGE_OFFSET
            );
            assert!(fringe[p] || index[p] == e, "pixel {p}");
        }
        for tau in [
            0.0, 12.0, 100.0, 150.0, 170.0, 300.0, 1979.0, 2010.0, 2043.0,
        ] {
            let shown = palette(data, tau);
            let picture = picture_palette(data, tau);
            let sky_level = shown[..32].iter().flatten().fold(0.0f32, |a, &c| a.max(c));
            for e in 0..128 {
                assert_eq!(picture[e], shown[e], "tau {tau} entry {e}");
                let f = picture[e + 128];
                for c in 0..3 {
                    assert!(f[c] <= shown[e][c], "tau {tau} entry {e}");
                    if tau < 1979.0 {
                        assert!(f[c] <= sky_level.max(0.0) + 1e-6 || f[c] == shown[e][c]);
                    }
                }
            }
        }
        // Black with the sky; the leaves' own colour once the sky is up.
        assert!(
            picture_palette(data, 100.0)[128..]
                .iter()
                .flatten()
                .all(|&c| c == 0.0)
        );
        let up = picture_palette(data, 300.0);
        assert!((0..128).all(|e| up[e + 128] == up[e]));
    }

    #[test]
    fn the_sky_level_keeps_the_sky() {
        let data = data();
        let level = sky_level(data);
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for (p, &b) in data.bg.iter().enumerate() {
            if b < LEAF_INDEX {
                assert_eq!(level[p], f32::from(b), "sky pixel {p}");
            } else {
                lo = lo.min(level[p]);
                hi = hi.max(level[p]);
            }
        }
        eprintln!("sky level over the leaves: {lo} ..= {hi}");
        // Converged (ruling MS-M1): every leaf level is an average of sky
        // levels 1..=18.
        assert!(lo >= 1.0 && hi <= 18.0, "leaf levels {lo} ..= {hi}");
    }
}

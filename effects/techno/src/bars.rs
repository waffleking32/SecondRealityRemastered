//! The bars (spec §4.4): the three replays' stripes, their corners and axes,
//! the eight-page schedule, the beat pulse, the bar palette and the doit3
//! scroll.
//!
//! Adapted from the port: `SecondRealityRust/bins/secondreality/src/parts/techno/`
//! `bars.rs` (`doit_tick`, `doit2_motion`, `doit3_pre`/`doit3_post`,
//! `upload_bar`/`bar_read`), `boxes.rs` (`boxes`) and `tables.rs`
//! (`bar_palette`). The 1-bit buffer, the clipper and the XOR fill are not
//! modelled: a stripe is 11 quads, and a pixel's colour is the count of the
//! layers that cover it.

use srr_core::Style;

use crate::sin1024::SIN1024;

/// doit1's first draw tick.
pub const DOIT1_TICK: i64 = 1438;
/// doit2's first draw tick (1858 presents nothing).
pub const DOIT2_TICK: i64 = 1859;
/// doit3's first draw tick (2699 is its mode set).
pub const DOIT3_TICK: i64 = 2700;
/// One past doit3's last draw: the music frame counter cuts it.
pub const BARS_END_TICK: i64 = 3396;
/// `KOE.C:328-330`: doit1 draws 420 frames, doit2 840; doit3 is cut at 696.
pub const DOIT_LENS: [usize; 3] = [420, 840, 696];
/// doit3's countdown (`doit_count < 333`) first steps the scroll here.
pub const SCROLL_TICK: i64 = 3347;

/// One drawn stripe: `rot` picks the axes, `vm` the box spacing (the value
/// drawn, so doit2's and doit3's `vm/64`), and the centre in reference pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stripe {
    pub rot: i32,
    pub vm: i32,
    pub centre: [i32; 2],
}

/// The float twin of [`Stripe`], for smooth interpolation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StripeF {
    pub rot: f64,
    pub vm: f64,
    pub centre: [f64; 2],
}

impl From<Stripe> for StripeF {
    fn from(s: Stripe) -> StripeF {
        StripeF {
            rot: f64::from(s.rot),
            vm: f64::from(s.vm),
            centre: s.centre.map(f64::from),
        }
    }
}

fn sin(i: i32) -> i32 {
    i32::from(SIN1024[i.rem_euclid(1024) as usize])
}

/// doit1 (`KOE.C:340-390`): rot 45, +2 a frame; vm 50 bouncing above 25.
pub fn doit1() -> Vec<Stripe> {
    let (mut rot, mut vm, mut vma) = (45, 50, 0);
    (0..DOIT_LENS[0])
        .map(|_| {
            let s = Stripe {
                rot,
                vm,
                centre: [160, 100],
            };
            rot += 2;
            vm += vma;
            if vm < 25 {
                vm -= vma;
                vma = -vma;
            }
            vma -= 1;
            s
        })
        .collect()
}

/// doit2's and doit3's motion state (`doit2_motion`).
struct Motion {
    rot: i32,
    rota: i32,
    vm: i32,
    vma: i32,
}

impl Motion {
    fn new(rot: i32) -> Motion {
        Motion {
            rot,
            rota: 10,
            vm: 100 * 64,
            vma: 0,
        }
    }

    fn step(&mut self) {
        self.rot += self.rota / 10;
        self.vm += self.vma;
        if self.vm < 0 {
            self.vm -= self.vma;
            self.vma = -self.vma;
        }
        self.vma -= 1;
        self.rota += 1;
    }
}

/// doit2 (`KOE.C:395-450`): rot 50, rota 10, vm 6400, drawn with vm/64.
pub fn doit2() -> Vec<Stripe> {
    let mut m = Motion::new(50);
    (0..DOIT_LENS[1])
        .map(|_| {
            let s = Stripe {
                rot: m.rot,
                vm: m.vm / 64,
                centre: [160, 100],
            };
            m.step();
            s
        })
        .collect()
}

/// doit3 (`KOE.C:455-577`): the doit2 motion from rot 45 about the spiral
/// centre `rot2 = 17j`, cut at 696 draws.
pub fn doit3() -> Vec<Stripe> {
    let mut m = Motion::new(45);
    (0..DOIT_LENS[2] as i32)
        .map(|j| {
            let rot2 = 17 * j;
            // C's `/` truncates toward zero, as Rust's does.
            let centre = if rot2 < 32 {
                [sin(rot2) * rot2 / 8 + 160, sin(rot2 + 256) * rot2 / 8 + 100]
            } else {
                [sin(rot2) / 4 + 160, sin(rot2 + 256) / 4 + 100]
            };
            let s = Stripe {
                rot: m.rot,
                vm: m.vm / 64,
                centre,
            };
            m.step();
            s
        })
        .collect()
}

/// The 11 boxes' integer corners (`KOE.C:356-370`, the port's `boxes`), with
/// C's truncating division. Box i is c = 2i − 10; its corners are in the
/// order (−h−v), (−h+v), (+h+v), (+h−v).
pub fn corners(s: &Stripe) -> [[[i32; 2]; 4]; 11] {
    let (rot, vm) = (s.rot, s.vm);
    let hx = sin(rot) * 16 * 6 / 5;
    let hy = sin(rot + 256) * 16;
    let vx = sin(rot + 256) * 6 / 5 * vm / 100;
    let vy = sin(rot + 512) * vm / 100;
    std::array::from_fn(|i| {
        let c = 2 * i as i32 - 10;
        let corner = |sh: i32, sv: i32| {
            [
                (sh * hx + sv * vx + 2 * c * vx) / 16 + s.centre[0],
                (sh * hy + sv * vy + 2 * c * vy) / 16 + s.centre[1],
            ]
        };
        [corner(-1, -1), corner(-1, 1), corner(1, 1), corner(1, -1)]
    })
}

/// The analytic sine on the table's scale: 256·sin(2π·i/1024).
fn sin_f(i: f64) -> f64 {
    256.0 * (std::f64::consts::TAU * i / 1024.0).sin()
}

/// A stripe's centre and half-axes h, v in reference pixels, unrounded: a
/// point is inside iff p − centre = a·h + b·v with |a| ≤ 1, |b| ≤ 21 and
/// `(b + 1) mod 4 < 2`.
pub fn axes(s: &StripeF) -> ([f64; 2], [f64; 2], [f64; 2]) {
    let h = [sin_f(s.rot) * 6.0 / 5.0, sin_f(s.rot + 256.0)];
    let v = [
        sin_f(s.rot + 256.0) * 6.0 / 5.0 * s.vm / 100.0 / 16.0,
        sin_f(s.rot + 512.0) * s.vm / 100.0 / 16.0,
    ];
    (s.centre, h, v)
}

/// A stripe: which doit (1–3) and its draw number within it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StripeId {
    pub doit: u8,
    pub n: u32,
}

/// The pages' time machine, replayed: for each draw tick, the stripes in the
/// four planes of the page just written.
#[derive(Debug, Clone)]
pub struct Schedule {
    ticks: Vec<Option<[Option<StripeId>; 4]>>,
}

impl Default for Schedule {
    fn default() -> Self {
        Self::new()
    }
}

impl Schedule {
    /// Replays the three doits' page and plane writes once.
    pub fn new() -> Schedule {
        let span = (BARS_END_TICK - DOIT1_TICK) as usize;
        let mut ticks = vec![None; span];
        // pages[page][plane]: the stripe last written there, and when.
        let mut pages = [[None::<(StripeId, usize)>; 4]; 8];
        let mut seq = 0usize;
        let mut draw = |pages: &mut [[Option<(StripeId, usize)>; 4]; 8],
                        tick: i64,
                        id: StripeId,
                        page: usize,
                        plane: usize| {
            pages[page][plane] = Some((id, seq));
            seq += 1;
            let mut held: Vec<(StripeId, usize)> = pages[page].iter().flatten().copied().collect();
            held.sort_by_key(|&(_, when)| std::cmp::Reverse(when));
            let mut layers = [None; 4];
            for (l, (id, _)) in layers.iter_mut().zip(held) {
                *l = Some(id);
            }
            ticks[(tick - DOIT1_TICK) as usize] = Some(layers);
        };
        // doit1 and doit2: draw n writes page n mod 8, plane (n div 8) mod 4;
        // doit2 starts over at page 0 on the pages doit1 left.
        for (doit, start) in [(1u8, DOIT1_TICK), (2, DOIT2_TICK)] {
            for n in 0..DOIT_LENS[usize::from(doit) - 1] {
                let id = StripeId { doit, n: n as u32 };
                draw(&mut pages, start + n as i64, id, n % 8, (n / 8) % 4);
            }
        }
        // doit3's prologue clears the memory; draw j writes page 2j mod 8,
        // plane (j div 4) mod 4.
        pages = [[None; 4]; 8];
        for j in 0..DOIT_LENS[2] {
            let id = StripeId {
                doit: 3,
                n: j as u32,
            };
            draw(
                &mut pages,
                DOIT3_TICK + j as i64,
                id,
                (2 * j) % 8,
                (j / 4) % 4,
            );
        }
        Schedule { ticks }
    }

    /// The four layers shown at a draw tick (1438–1857, 1859–2698 or
    /// 2700–3395): layer 0 is the stripe just drawn, then the older ones,
    /// most recent first. `None` is an empty plane.
    pub fn layers(&self, tick: i64) -> [Option<StripeId>; 4] {
        (DOIT1_TICK..BARS_END_TICK)
            .contains(&tick)
            .then(|| self.ticks[(tick - DOIT1_TICK) as usize])
            .flatten()
            .unwrap_or_else(|| panic!("tick {tick} draws no stripe"))
    }
}

/// The first ticks of the rows with `row & 7 == 7`, from 1464 to 3372.
#[rustfmt::skip]
pub const BEATS: [i64; 60] = [
    1464, 1497, 1529, 1561, 1594, 1626, 1658, 1691, 1723, 1755, 1788, 1820, 1852, 1885, 1917,
    1949, 1982, 2014, 2046, 2079, 2111, 2143, 2176, 2208, 2240, 2273, 2305, 2337, 2370, 2402,
    2434, 2467, 2499, 2531, 2564, 2596, 2629, 2661, 2693, 2726, 2758, 2790, 2823, 2855, 2887,
    2920, 2952, 2984, 3017, 3049, 3081, 3114, 3146, 3178, 3211, 3243, 3275, 3308, 3340, 3372,
];

/// The beat pulse's palette block (0–15): `max(0, 15 − (T − B − 1))` for the
/// latest beat B ≤ T − 1, 0 before the first. Classic at whole ticks; smooth
/// decays continuously from 15 at B + 1.
pub fn block(ticks: f64, style: Style) -> f64 {
    let t = match style {
        Style::Classic => ticks.floor(),
        Style::Smooth => ticks,
    };
    match BEATS.iter().rev().find(|&&b| b as f64 <= t - 1.0) {
        Some(&b) => (15.0 - (t - b as f64 - 1.0)).max(0.0),
        None => 0.0,
    }
}

/// `tables::bar_palette`'s entry for block c and n covering layers: the
/// popcount base scaled by `(10 + c)/10`, `(10 + c·7/9)/10`,
/// `(10 + c·5/9)/10`, integer and clamped at 63.
fn palette_entry(c: i32, layers: u32) -> [i32; 3] {
    const BASE: [[i32; 3]; 5] = [
        [0, 0, 0],
        [38 * 64 / 111, 33 * 64 / 111, 44 * 64 / 111],
        [52 * 64 / 111, 45 * 64 / 111, 58 * 64 / 111],
        [67 * 64 / 111, 61 * 64 / 111, 73 * 64 / 111],
        [83 * 64 / 111, 77 * 64 / 111, 89 * 64 / 111],
    ];
    let [r, g, b] = BASE[layers as usize];
    [
        (r * (10 + c * 9 / 9) / 10).min(63),
        (g * (10 + c * 7 / 9) / 10).min(63),
        (b * (10 + c * 5 / 9) / 10).min(63),
    ]
}

/// The bar palette's 6-bit colour for `layers` (0–4) covering layers at
/// block `block`: integer at whole blocks (`tables::bar_palette`),
/// interpolated between them.
pub fn colour(block: f64, layers: u32) -> [f32; 3] {
    assert!(layers <= 4, "{layers} layers");
    let b = block.clamp(0.0, 15.0);
    let lo = b.floor();
    let f = b - lo;
    let (a, z) = (
        palette_entry(lo as i32, layers),
        palette_entry((lo as i32 + 1).min(15), layers),
    );
    std::array::from_fn(|i| (f64::from(a[i]) + (f64::from(z[i]) - f64::from(a[i])) * f) as f32)
}

/// The scroll's x at a whole tick: 320 until [`SCROLL_TICK`], then each tick
/// `x −= xa/4`; if x < 0, x = 0, else `xa += 1`.
fn scroll_x(t: i64) -> i32 {
    let (mut x, mut xa) = (320, 0);
    for _ in SCROLL_TICK..=t {
        x -= xa / 4;
        if x < 0 {
            x = 0;
        } else {
            xa += 1;
        }
    }
    x
}

/// The doit3 scroll's offset in pixels: 320 up to 3347. Classic is the CRTC's
/// `8⌊x(T)/8⌋ + (x(T−1) & 7)`; smooth is x interpolated between ticks.
pub fn scroll_offset(ticks: f64, style: Style) -> f64 {
    let t = ticks.floor();
    let x = scroll_x(t as i64);
    match style {
        Style::Classic => f64::from(8 * (x / 8) + (scroll_x(t as i64 - 1) & 7)),
        Style::Smooth => {
            let x1 = scroll_x(t as i64 + 1);
            f64::from(x) + f64::from(x1 - x) * (ticks - t)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rv(s: &[Stripe]) -> Vec<(i32, i32)> {
        s.iter().map(|s| (s.rot, s.vm)).collect()
    }

    #[test]
    fn the_stripes_move_as_the_source() {
        let d1 = doit1();
        assert_eq!(d1.len(), 420);
        assert_eq!(
            rv(&d1[..6]),
            [(45, 50), (47, 50), (49, 49), (51, 47), (53, 44), (55, 40)]
        );
        assert!(d1.iter().all(|s| (29..=50).contains(&s.vm)));
        assert!(d1.iter().all(|s| s.centre == [160, 100]));
        assert_eq!((d1[419].rot, d1[419].vm), (883, 49));

        let d2 = doit2();
        assert_eq!(d2.len(), 840);
        assert_eq!(
            rv(&d2[..6]),
            [(50, 100), (51, 100), (52, 99), (53, 99), (54, 99), (55, 99)]
        );
        assert!(d2.iter().all(|s| (1..=100).contains(&s.vm)));

        let d3 = doit3();
        assert_eq!(d3.len(), 696);
        assert_eq!(
            d3[..5].iter().map(|s| s.rot).collect::<Vec<_>>(),
            [45, 46, 47, 48, 49]
        );
        assert_eq!(
            d3[..5].iter().map(|s| s.centre).collect::<Vec<_>>(),
            [[160, 100], [215, 639], [173, 162], [179, 160], [185, 158]]
        );
    }

    #[test]
    fn corners_truncate_as_c() {
        let c = corners(&Stripe {
            rot: 129,
            vm: 50,
            centre: [160, 100],
        });
        assert_eq!(c[5], [[-65, -73], [-51, -84], [385, 273], [371, 284]]);
    }

    #[test]
    fn the_axes_are_the_corners_unrounded() {
        // Box c = 0's (+h+v) corner is centre + h + v; the integer corner is
        // that truncated, within a pixel.
        let s = Stripe {
            rot: 129,
            vm: 50,
            centre: [160, 100],
        };
        let (c, h, v) = axes(&s.into());
        assert_eq!(c, [160.0, 100.0]);
        let k = corners(&s)[5][2];
        for i in 0..2 {
            assert!((c[i] + h[i] + v[i] - f64::from(k[i])).abs() < 1.5, "{i}");
        }
    }

    fn id(doit: u8, n: u32) -> Option<StripeId> {
        Some(StripeId { doit, n })
    }

    #[test]
    fn the_schedule_layers_are_the_ports_planes() {
        let s = Schedule::new();
        assert_eq!(s.layers(1480), [id(1, 42), id(1, 34), id(1, 26), id(1, 18)]);
        assert_eq!(
            s.layers(1864),
            [id(2, 5), id(1, 413), id(1, 405), id(1, 397)]
        );
        assert_eq!(s.layers(2750), [id(3, 50), id(3, 46), id(3, 42), id(3, 38)]);
        assert_eq!(s.layers(1438), [id(1, 0), None, None, None]);
        assert_eq!(s.layers(2701), [id(3, 1), None, None, None]);
    }

    /// `p` inside the convex quad `q`, edges included.
    fn quad_contains(q: &[[i32; 2]; 4], p: [f64; 2]) -> bool {
        let mut sign = 0.0f64;
        for i in 0..4 {
            let (a, b) = (q[i], q[(i + 1) % 4]);
            let (ax, ay) = (f64::from(a[0]), f64::from(a[1]));
            let (bx, by) = (f64::from(b[0]), f64::from(b[1]));
            let cross = (bx - ax) * (p[1] - ay) - (by - ay) * (p[0] - ax);
            if cross != 0.0 {
                if sign != 0.0 && cross.signum() != sign {
                    return false;
                }
                sign = cross.signum();
            }
        }
        sign != 0.0
    }

    fn coverage(tick: i64, x: i32, y: i32) -> usize {
        let stripes = [doit1(), doit2(), doit3()];
        let p = [f64::from(x) + 0.5, f64::from(y) + 0.5];
        Schedule::new()
            .layers(tick)
            .iter()
            .flatten()
            .filter(|id| {
                let s = &stripes[usize::from(id.doit) - 1][id.n as usize];
                corners(s).iter().any(|q| quad_contains(q, p))
            })
            .count()
    }

    /// The port's colour index is a 4-bit plane mask: its popcount is the
    /// number of covering layers (dumps at 1480, 1864 and 2750).
    #[test]
    fn classic_coverage_counts_match_the_port() {
        for (tick, x, y, n) in [
            (1480, 160, 100, 4),
            (1480, 77, 33, 2),
            (1480, 13, 187, 1),
            (1480, 200, 20, 0),
            (1864, 160, 100, 4),
            (1864, 13, 187, 2),
            (2750, 77, 33, 2),
            (2750, 13, 187, 1),
            (2750, 280, 60, 2),
            (2750, 60, 120, 2),
        ] {
            assert_eq!(coverage(tick, x, y), n, "tick {tick} ({x}, {y})");
        }
    }

    #[test]
    fn the_pulse_follows_the_beats() {
        for (t, b) in [
            (1464, 0.0),
            (1465, 15.0),
            (1479, 1.0),
            (1480, 0.0),
            (1864, 4.0),
            (2696, 13.0),
            (2700, 9.0),
            (1438, 0.0),
        ] {
            assert_eq!(block(t as f64, Style::Classic), b, "tick {t}");
            assert_eq!(block(t as f64 + 0.7, Style::Classic), b, "tick {t}.7");
        }
    }

    #[test]
    fn the_bar_palette_is_the_sources() {
        assert_eq!(colour(0.0, 1), [21.0, 19.0, 25.0]);
        assert_eq!(colour(15.0, 1), [52.0, 39.0, 45.0]);
        assert_eq!(colour(0.0, 4), [47.0, 44.0, 51.0]);
        // The port's `tables` check: block 2, entry 15 (four layers).
        assert_eq!(colour(2.0, 4), [56.0, 48.0, 56.0]);
        for c in [0.0, 7.5, 15.0] {
            assert_eq!(colour(c, 0), [0.0; 3]);
        }
        // Between blocks, the two neighbours interpolated.
        let (a, b, m) = (colour(3.0, 2), colour(4.0, 2), colour(3.25, 2));
        for i in 0..3 {
            assert!((m[i] - (0.75 * a[i] + 0.25 * b[i])).abs() < 1e-5);
        }
    }

    #[test]
    fn the_scroll_has_the_crtc_lag() {
        for t in [2700, 3000, 3347, 3348] {
            assert_eq!(scroll_offset(t as f64, Style::Classic), 320.0, "tick {t}");
        }
        for (t, o) in [
            (3351, 312.0),
            (3352, 319.0),
            (3360, 297.0),
            (3370, 257.0),
            (3380, 192.0),
            (3390, 102.0),
            (3395, 40.0),
        ] {
            assert_eq!(scroll_offset(t as f64, Style::Classic), o, "tick {t}");
        }
        // Smooth: x itself, interpolated (x is 319 at 3351, 318 at 3352).
        assert_eq!(scroll_offset(3351.0, Style::Smooth), 319.0);
        assert_eq!(scroll_offset(3351.5, Style::Smooth), 318.5);
    }
}

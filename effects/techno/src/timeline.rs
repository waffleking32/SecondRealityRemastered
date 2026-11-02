//! TECHNO's timeline (spec §3): which scene a tick shows, and its state.
//!
//! Adapted from the port: `SecondRealityRust/bins/secondreality/src/parts/techno/`
//! `mod.rs`'s phase machine, as fixed ticks measured from its `--part techno`
//! dumps.

use srr_core::Style;

use crate::bars::{self, Schedule, Stripe, StripeF, StripeId};
use crate::troll::{self, Picture};
use crate::{rings, wipe};

/// The first pass's first tick (0–2 are black).
pub const FIRST_PASS: i64 = 3;
/// The second pass's first tick.
pub const SECOND_PASS: i64 = 259;
/// The flash toward white over the frozen k = 987 picture.
pub const FLASH: i64 = 1247;
/// The white page; the wipes follow.
pub const WHITE: i64 = 1250;
/// doit1's first draw.
pub const DOIT1: i64 = 1438;
/// doit2's first draw (1858 holds 1857).
pub const DOIT2: i64 = 1859;
/// doit3's first draw (2699 is black).
pub const DOIT3: i64 = 2700;
/// The troll's mode set: black until the pan.
pub const BARS_END: i64 = 3396;
/// The troll's pan starts.
pub const TROLL_PAN: i64 = 3445;
/// The ripple starts.
pub const RIPPLE: i64 = 3498;
/// The last frame.
pub const LAST: i64 = 3967;
/// The part's length.
pub const DURATION_TICKS: f64 = 3968.0;

/// One bar layer's geometry in reference pixels. Classic fills `corners`
/// (the 11 integer-cornered quads) and leaves the rest zero; smooth fills
/// `centre`, `h` and `v` (see [`bars::axes`]) and leaves `corners` zero.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayerGeom {
    pub corners: [[[f32; 2]; 4]; 11],
    pub centre: [f32; 2],
    pub h: [f32; 2],
    pub v: [f32; 2],
}

/// A bars frame: up to four layers (0 the newest), the pulse's block and
/// the doit3 scroll σ = (320 − offset)/320.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarsState {
    pub layers: [Option<LayerGeom>; 4],
    pub block: f64,
    pub scroll: f64,
}

/// What a tick shows. `Bars` carries its four layers' 44 corners inline
/// (about 1.5 KB): one small value a frame, kept `Copy` rather than boxed.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Scene {
    Black,
    Rings(rings::Params),
    Wipe(wipe::Wipe),
    Bars(BarsState),
    /// `slide` is σ = (320 − xpos)/320; `fade` the 6-bit palette offset;
    /// `rest` is the edge extension's weight, from 0 to 1 once the pan has
    /// reached 320 (ruling TC6; [`troll::rest`]).
    Troll {
        slide: f64,
        fade: f64,
        rest: f64,
    },
}

/// The whole part, replayed once.
#[derive(Debug, Clone)]
pub struct Timeline {
    picture: Picture,
    stripes: [Vec<Stripe>; 3],
    schedule: Schedule,
}

impl Timeline {
    /// Decodes the troll and runs the stripe and page replays.
    pub fn new() -> anyhow::Result<Timeline> {
        Ok(Timeline {
            picture: troll::decode()?,
            stripes: [bars::doit1(), bars::doit2(), bars::doit3()],
            schedule: Schedule::new(),
        })
    }

    /// The troll picture.
    pub fn picture(&self) -> &Picture {
        &self.picture
    }

    /// The scene at `ticks`, clamped to `[0, 3967.999]`.
    ///
    /// - 0–2, 2699 and 3396–3444 are black.
    /// - 1437 holds 1436, and 1858 holds 1857. In smooth, the whole-tick 1857
    ///   state holds over [1857, 1859): no snap back.
    pub fn at(&self, ticks: f64, style: Style) -> Scene {
        let t = ticks.clamp(0.0, LAST as f64 + 0.999);
        let held = |hold: i64, from: f64| -> f64 {
            match style {
                Style::Classic if t.floor() as i64 == hold + 1 => hold as f64,
                Style::Smooth if (hold as f64..hold as f64 + 2.0).contains(&t) => hold as f64,
                _ => from,
            }
        };
        if t < FIRST_PASS as f64 {
            Scene::Black
        } else if t < WHITE as f64 {
            Scene::Rings(rings::params(t, style))
        } else if t < DOIT1 as f64 {
            let t = if t >= 1437.0 { 1436.0 } else { t };
            Scene::Wipe(wipe::at(t, style))
        } else if t < (DOIT3 - 1) as f64 {
            Scene::Bars(self.bars(held(DOIT2 - 2, t), style))
        } else if t < DOIT3 as f64 {
            Scene::Black
        } else if t < BARS_END as f64 {
            Scene::Bars(self.bars(t, style))
        } else if t < TROLL_PAN as f64 {
            Scene::Black
        } else {
            Scene::Troll {
                slide: (320.0 - troll::xpos(t, style)) / 320.0,
                fade: troll::fade(t, style),
                rest: troll::rest(t, style),
            }
        }
    }

    fn stripe(&self, id: StripeId) -> &[Stripe] {
        &self.stripes[usize::from(id.doit) - 1]
    }

    /// A bars frame at a draw tick's time (holds already applied).
    fn bars(&self, t: f64, style: Style) -> BarsState {
        let tick = t.floor();
        let f = t - tick;
        let ids = self.schedule.layers(tick as i64);
        let layers = ids.map(|id| {
            id.map(|id| {
                let all = self.stripe(id);
                let n = id.n as usize;
                match style {
                    Style::Classic => LayerGeom {
                        corners: bars::corners(&all[n]).map(|q| q.map(|p| p.map(|v| v as f32))),
                        centre: [0.0; 2],
                        h: [0.0; 2],
                        v: [0.0; 2],
                    },
                    Style::Smooth => {
                        let (a, b) = (
                            StripeF::from(all[n]),
                            StripeF::from(all[(n + 1).min(all.len() - 1)]),
                        );
                        let lerp = |x: f64, y: f64| x + (y - x) * f;
                        // doit3's spiral centre jumps for j < 2: not interpolated.
                        let centre = if id.doit == 3 && n < 2 {
                            a.centre
                        } else {
                            [
                                lerp(a.centre[0], b.centre[0]),
                                lerp(a.centre[1], b.centre[1]),
                            ]
                        };
                        let s = StripeF {
                            rot: lerp(a.rot, b.rot),
                            vm: lerp(a.vm, b.vm),
                            centre,
                        };
                        let (c, h, v) = bars::axes(&s);
                        LayerGeom {
                            corners: [[[0.0; 2]; 4]; 11],
                            centre: c.map(|x| x as f32),
                            h: h.map(|x| x as f32),
                            v: v.map(|x| x as f32),
                        }
                    }
                }
            })
        });
        BarsState {
            layers,
            block: bars::block(t, style),
            scroll: (320.0 - bars::scroll_offset(t, style)) / 320.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tl() -> Timeline {
        Timeline::new().unwrap()
    }

    fn bars_of(s: Scene) -> BarsState {
        match s {
            Scene::Bars(b) => b,
            other => panic!("not bars: {other:?}"),
        }
    }

    #[test]
    fn the_timeline_follows_the_ports_ticks() {
        let t = tl();
        for style in [Style::Classic, Style::Smooth] {
            let at = |x: f64| t.at(x, style);
            assert_eq!(at(2.0), Scene::Black);
            assert_eq!(at(0.0), Scene::Black);
            assert!(matches!(at(3.0), Scene::Rings(p) if p.pass == rings::Pass::First));
            assert!(matches!(at(258.0), Scene::Rings(p) if p.pass == rings::Pass::First));
            assert!(matches!(at(259.0), Scene::Rings(p) if p.pass == rings::Pass::Second));
            assert!(matches!(at(1249.0), Scene::Rings(_)));
            assert!(matches!(at(1250.0), Scene::Wipe(w) if w.flash == 256.0));
            assert_eq!(at(1437.0), at(1436.0));
            assert!(matches!(at(1438.0), Scene::Bars(_)));
            assert_eq!(at(1858.0), at(1857.0));
            assert!(matches!(at(1859.0), Scene::Bars(_)));
            assert_eq!(at(2699.0), Scene::Black);
            assert!(matches!(at(2700.0), Scene::Bars(_)));
            assert!(matches!(at(3395.0), Scene::Bars(_)));
            assert_eq!(at(3396.0), Scene::Black);
            assert_eq!(at(3444.0), Scene::Black);
            assert!(
                matches!(at(3445.0), Scene::Troll { slide, rest, .. } if slide == 1.0 && rest == 0.0)
            );
            assert!(matches!(at(3496.9), Scene::Troll { rest, .. } if rest == 0.0));
            assert!(matches!(at(3497.0), Scene::Troll { slide, rest, .. }
                if slide == 0.0 && rest == troll::rest(3497.0, style)));
            assert!(
                matches!(at(3548.0), Scene::Troll { slide, fade, rest } if slide == 0.0 && fade == 0.0 && rest == 1.0)
            );
            assert_eq!(at(5000.0), at(3967.999));
            assert_eq!(at(-3.0), Scene::Black);
        }
        let c = |x: f64| t.at(x, Style::Classic);
        assert_eq!(bars_of(c(3395.0)).scroll, (320.0 - 40.0) / 320.0);
        assert_eq!(bars_of(c(2000.0)).scroll, 0.0);
        let b = bars_of(c(1480.0));
        assert_eq!(b.block, 0.0);
        assert_eq!(b.layers.iter().flatten().count(), 4);
        let want = bars::corners(&bars::doit1()[42]);
        assert_eq!(
            b.layers[0].unwrap().corners[5][0],
            want[5][0].map(|v| v as f32)
        );
        assert_eq!(bars_of(c(1438.0)).layers[1], None);
        assert!(matches!(c(3498.0), Scene::Troll { fade, .. } if fade == 45.0));
    }

    #[test]
    fn smooth_interpolates_within_phases() {
        let t = tl();
        let s = |x: f64| t.at(x, Style::Smooth);
        assert!(
            matches!(s(1304.5), Scene::Wipe(w) if w.cleared[0] == 2.5 * 3.5 / 2.0),
            "{:?}",
            s(1304.5)
        );
        assert_eq!(troll::xpos(3497.5, Style::Smooth), 320.0);
        assert_eq!(bars::block(1465.5, Style::Smooth), 14.5);
        assert_eq!(bars_of(s(1465.5)).block, 14.5);

        // Layer 0 at 1480.5 is doit1 42 (rot 129) halfway to 43 (rot 131).
        let l0 = bars_of(s(1480.5)).layers[0].unwrap();
        let d1 = bars::doit1();
        let half = StripeF {
            rot: 130.0,
            vm: (f64::from(d1[42].vm) + f64::from(d1[43].vm)) / 2.0,
            centre: [160.0, 100.0],
        };
        let (c, h, v) = bars::axes(&half);
        assert_eq!(l0.centre, c.map(|x| x as f32));
        assert_eq!(l0.h, h.map(|x| x as f32));
        assert_eq!(l0.v, v.map(|x| x as f32));

        // doit3's spiral centre is not interpolated for j < 2.
        let l0 = bars_of(s(2700.5)).layers[0].unwrap();
        assert_eq!(l0.centre, [160.0, 100.0]);
        // From j 2 it is.
        let l0 = bars_of(s(2702.5)).layers[0].unwrap();
        assert_eq!(l0.centre, [176.0, 161.0]);

        // The hold has no snap back.
        assert_eq!(s(1857.5), s(1857.0));
        assert_eq!(s(1858.0), s(1857.0));
        assert_eq!(s(1858.9), s(1857.0));
        assert_eq!(s(1437.5), s(1436.0));
        // Smooth scroll: x interpolated.
        assert_eq!(bars_of(s(3351.5)).scroll, (320.0 - 318.5) / 320.0);
        assert!(matches!(s(3498.5), Scene::Troll { fade, .. } if fade == 43.5));
    }

    #[test]
    fn layer_ids_round_trip() {
        // Every scheduled stripe exists in its replay.
        let t = tl();
        for tick in (DOIT1..BARS_END).filter(|&x| x != 1858 && x != 2699) {
            for StripeId { doit, n } in t.schedule.layers(tick).into_iter().flatten() {
                assert!((n as usize) < t.stripes[usize::from(doit) - 1].len());
            }
        }
    }
}

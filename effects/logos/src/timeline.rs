//! A tick to each part's state (spec §3, §4.3–§4.5).
//!
//! Adapted from the port: `SecondRealityRust/bins/secondreality/src/parts/`
//! `beglogo.rs`, `endlogo.rs` and `jplogo.rs` (`Jplogo::frame`'s phases), as
//! fixed ticks measured from their dumps. A state depends only on the time
//! asked for, never on earlier calls.

use srr_core::Style;

use crate::fade::{self, FadeC, Part};
use crate::jelly::{Jelly, Smooth};
use crate::picture::Picture;

/// Which of the three parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Beg,
    Jp,
    End,
}

impl Kind {
    /// The part's length in ticks: BEGLOGO 172, JPLOGO 785, ENDLOGO 608.
    pub const fn duration_ticks(self) -> i64 {
        match self {
            Kind::Beg => 172,
            Kind::Jp => 785,
            Kind::End => 608,
        }
    }

    /// The last whole tick, which holds after the end.
    pub const fn last_tick(self) -> i64 {
        self.duration_ticks() - 1
    }

    /// `ticks` clamped to [0, the last whole tick], so the last frame holds after the end; NaN
    /// is 0.
    pub fn clamp_ticks(self, ticks: f64) -> f64 {
        if ticks.is_nan() {
            0.0
        } else {
            ticks.clamp(0.0, self.last_tick() as f64)
        }
    }

    /// The part's name, which is also its art slot's.
    pub const fn name(self) -> &'static str {
        match self {
            Kind::Beg => "beglogo",
            Kind::Jp => "jplogo",
            Kind::End => "endlogo",
        }
    }
}

/// BEGLOGO's or ENDLOGO's palette at a time. The classic DAC is carried
/// inline (768 bytes): one small value a frame, kept `Copy` rather than
/// boxed.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PictureFade {
    /// The tick's integer 6-bit DAC ([`fade::classic`]).
    Classic([[u8; 3]; 256]),
    /// The real fade ([`fade::smooth_c`]), applied per tap.
    Smooth(FadeC),
}

/// JPLOGO's jelly at a time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum JellyState<'a> {
    /// Classic entry ticks (≤ 84): the integer display offset s; the shader
    /// uses `jelly::scaled_offset(s, k)`.
    Entry { s: i32 },
    /// Classic doit ticks (≥ 85): rows −160..399 ([`Jelly::classic_rows`]).
    Rows(&'a [[i16; 2]]),
    /// Smooth: the continuous state ([`Jelly::smooth`]).
    Smooth(Smooth),
}

/// What a part shows at a time.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LogoState<'a> {
    Picture { fade: PictureFade },
    Jelly { jelly: JellyState<'a> },
}

/// One part's timeline: its picture's palette (BEGLOGO, ENDLOGO) or the
/// jelly's tables and replay (JPLOGO), built once.
#[derive(Debug)]
pub enum Timeline {
    Picture { part: Part, picture: Picture },
    Jelly(Jelly),
}

impl Timeline {
    /// The timeline of `kind`. `picture` is the part's own picture
    /// (BEGLOGO, ENDLOGO; JPLOGO ignores it).
    pub fn new(kind: Kind, picture: &Picture) -> Timeline {
        match kind {
            Kind::Beg => Timeline::Picture {
                part: Part::Beg,
                picture: picture.clone(),
            },
            Kind::End => Timeline::Picture {
                part: Part::End,
                picture: picture.clone(),
            },
            Kind::Jp => Timeline::Jelly(Jelly::new()),
        }
    }

    /// The part this timeline is.
    pub fn kind(&self) -> Kind {
        match self {
            Timeline::Picture {
                part: Part::Beg, ..
            } => Kind::Beg,
            Timeline::Picture {
                part: Part::End, ..
            } => Kind::End,
            Timeline::Jelly(_) => Kind::Jp,
        }
    }

    /// The state at `ticks` (real), clamped to 0 and the last whole tick.
    /// Classic takes the whole tick `⌊ticks⌋`.
    pub fn at(&self, ticks: f64, style: Style) -> LogoState<'_> {
        let last = self.kind().last_tick();
        let t = if ticks.is_nan() {
            0.0
        } else {
            ticks.clamp(0.0, last as f64)
        };
        let tick = t.floor() as i64;
        match (self, style) {
            (Timeline::Picture { part, picture }, Style::Classic) => LogoState::Picture {
                fade: PictureFade::Classic(fade::classic(*part, picture, tick)),
            },
            (Timeline::Picture { part, .. }, Style::Smooth) => LogoState::Picture {
                fade: PictureFade::Smooth(fade::smooth_c(*part, t)),
            },
            (Timeline::Jelly(jelly), Style::Classic) => LogoState::Jelly {
                jelly: match jelly.entry_s(tick) {
                    Some(s) => JellyState::Entry { s },
                    None => JellyState::Rows(jelly.classic_rows(tick)),
                },
            },
            (Timeline::Jelly(jelly), Style::Smooth) => LogoState::Jelly {
                jelly: JellyState::Smooth(jelly.smooth(t)),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jelly::{BLACK, ROW_MIN, Row};
    use crate::picture;

    fn dac(state: LogoState<'_>) -> [[u8; 3]; 256] {
        match state {
            LogoState::Picture {
                fade: PictureFade::Classic(d),
            } => d,
            other => panic!("not a classic picture: {other:?}"),
        }
    }

    fn smooth_fade(state: LogoState<'_>) -> FadeC {
        match state {
            LogoState::Picture {
                fade: PictureFade::Smooth(f),
            } => f,
            other => panic!("not a smooth picture: {other:?}"),
        }
    }

    /// BEGLOGO and ENDLOGO: classic is `fade::classic` at the whole tick, smooth
    /// `fade::smooth_c` at the real one, both clamped to [0, the last tick].
    #[test]
    fn the_pictures_fade_at_the_clamped_time() {
        for (kind, part, pic) in [
            (Kind::Beg, Part::Beg, picture::beglogo().unwrap()),
            (Kind::End, Part::End, picture::endlogo().unwrap()),
        ] {
            let tl = Timeline::new(kind, &pic);
            assert_eq!(tl.kind(), kind);
            let last = kind.last_tick() as f64;
            let c = |t| dac(tl.at(t, Style::Classic));
            let s = |t| smooth_fade(tl.at(t, Style::Smooth));
            assert_eq!(c(43.9), fade::classic(part, &pic, 43));
            assert_eq!(s(106.5), fade::smooth_c(part, 106.5));
            for t in [-5.0, f64::NAN] {
                assert_eq!(c(t), fade::classic(part, &pic, 0), "{kind:?} {t}");
                assert_eq!(s(t), fade::smooth_c(part, 0.0), "{kind:?} {t}");
            }
            for t in [last + 0.99, 10_000.0] {
                assert_eq!(c(t), fade::classic(part, &pic, last as i64), "{kind:?} {t}");
                assert_eq!(s(t), fade::smooth_c(part, last), "{kind:?} {t}");
            }
        }
    }

    /// JPLOGO: classic's entry offsets to tick 84, then the row table from 85;
    /// smooth is the jelly's continuous state.
    #[test]
    fn the_jelly_enters_then_bounces() {
        let strip = picture::jplogo_strip().unwrap();
        let tl = Timeline::new(Kind::Jp, &strip);
        assert_eq!(tl.kind(), Kind::Jp);
        let Timeline::Jelly(jelly) = &tl else {
            unreachable!()
        };
        let c = |t| match tl.at(t, Style::Classic) {
            LogoState::Jelly { jelly } => jelly,
            other => panic!("{other:?}"),
        };
        let s = |t| match tl.at(t, Style::Smooth) {
            LogoState::Jelly {
                jelly: JellyState::Smooth(s),
            } => s,
            other => panic!("{other:?}"),
        };
        assert_eq!(c(0.0), JellyState::Entry { s: 400 });
        assert_eq!(c(1.0), JellyState::Entry { s: 399 });
        assert_eq!(c(83.0), JellyState::Entry { s: 0 });
        assert_eq!(c(84.0), JellyState::Entry { s: 0 });
        assert_eq!(c(85.0), JellyState::Rows(jelly.classic_rows(85)));
        assert_eq!(c(462.0), JellyState::Rows(jelly.classic_rows(462)));
        assert_eq!(c(463.0), JellyState::Rows(jelly.classic_rows(463)));
        assert_eq!(c(784.0), JellyState::Rows(jelly.classic_rows(784)));
        // 85 is counter 1: (39, 398); 463 the settled picture.
        let JellyState::Rows(r85) = c(85.0) else {
            unreachable!()
        };
        let row = |rows: &[[i16; 2]], r: i32| Row::of(rows[(r - ROW_MIN) as usize]);
        assert_eq!(row(r85, 38), Row::Black);
        assert!(matches!(row(r85, 39), Row::Drawn { b: 0, .. }));
        assert!(matches!(row(r85, 397), Row::Drawn { .. }));
        assert_eq!(row(r85, 398), Row::Black);
        let JellyState::Rows(r463) = c(463.0) else {
            unreachable!()
        };
        for r in ROW_MIN..400 {
            let want = if r < 0 {
                Row::of(BLACK)
            } else {
                Row::Drawn {
                    b: r as i16,
                    a: 184,
                }
            };
            assert_eq!(row(r463, r), want, "row {r}");
        }
        assert_ne!(c(462.0), c(463.0));
        assert_eq!(s(0.0).s, 400.0);
        assert_eq!(s(1.0).s, 399.0);
        assert_eq!(s(83.0).s, 0.0);
        assert_eq!((s(84.0).y1, s(84.0).y2, s(84.0).s), (0.0, 400.0, 0.0));
        assert_eq!(s(85.0), jelly.smooth(85.0));
        assert_eq!(s(462.0), jelly.smooth(462.0));
        assert_eq!(s(84.25), jelly.smooth(84.25));
        assert_eq!((s(464.0).y1, s(464.0).y2), (0.0, 400.0));
        assert_eq!((s(784.0).y1, s(784.0).y2), (0.0, 400.0));
        assert_eq!(c(10_000.0), c(784.0));
        assert_eq!(c(784.99), c(784.0));
        assert_eq!(s(10_000.0), s(784.0));
    }
}

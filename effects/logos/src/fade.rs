//! BEGLOGO's and ENDLOGO's palette fades (spec §4.3, §4.4).
//!
//! Adapted from the port: `SecondRealityRust/bins/secondreality/src/parts/`
//! `logo.rs` (`white_to_picture`), `beglogo.rs` (`LEAD_IN_TICKS`,
//! `FADE_FIRST_INDEX`, `FADE_STEPS`) and `endlogo.rs` (`FADE_IN_FIRST_INDEX`,
//! `fade_out_step`, the gate's tick). The palette is the whole 256 entries:
//! `setpalarea`'s short upload is out of scope (spec §4.8), and every index
//! either picture uses is inside it.

use crate::picture::Picture;

/// BEGLOGO's fade-in: `c = 0` at tick 42 (`FADE_FIRST_INDEX` 446 − 404),
/// `c = 128` (the picture) at 170.
pub const BEG_FADE_IN: i64 = 42;
/// ENDLOGO's fade-in: `c = 0` at tick 47 (`FADE_IN_FIRST_INDEX` 451 − 404).
pub const END_FADE_IN: i64 = 47;
/// ENDLOGO's fade-out, classic: `c = 63` at tick 543 (26:49 first at 540,
/// the check's one-tick read, `GATE_ALIGNMENT_TICKS`, then `:112`).
pub const END_FADE_OUT: i64 = 543;
/// The fade-in's last step, `c = 128`.
const IN_STEPS: i64 = 128;
/// The fade-out's `c = 64` (the picture); classic starts one below.
const OUT_STEPS: i64 = 64;

/// Which picture part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Beg,
    End,
}

/// What a tick's palette is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Every entry 63.
    White,
    /// `((128 − c)·63 + v·c)/128`, white at c 0, the picture at 128.
    In,
    /// The picture's own palette.
    Held,
    /// `v·c/64`, the picture at c 64, black at 0.
    Out,
    /// Every entry 0.
    Black,
}

/// A fade state: its kind and real `c`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FadeC {
    pub kind: Kind,
    pub c: f64,
}

/// One 6-bit channel `v` under the fade, real.
pub fn apply(kind: Kind, c: f64, v: f64) -> f64 {
    match kind {
        Kind::White => 63.0,
        Kind::In => ((128.0 - c) * 63.0 + v * c) / 128.0,
        Kind::Held => v,
        Kind::Out => v * c / 64.0,
        Kind::Black => 0.0,
    }
}

/// The fade as an affine map of a display value in linear light: `(k, t)`
/// with `out = mix(k, v, t)`, `k` the colour faded toward (0 black, 1 white)
/// and `t` how much of the picture shows. For a palette entry `v` (6-bit)
/// this is [`apply`]: `mix(k, v/63, t) = apply(kind, c, v)/63`. Replacement
/// art, which has no palette, fades by this map.
pub fn art_fade(kind: Kind, c: f64) -> (f64, f64) {
    match kind {
        Kind::White => (1.0, 0.0),
        Kind::In => (1.0, c / 128.0),
        Kind::Held => (0.0, 1.0),
        Kind::Out => (0.0, c / 64.0),
        Kind::Black => (0.0, 0.0),
    }
}

/// The picture's palette under the smooth fade `f`, real 6-bit values: the
/// input of the picture enhancer's palette-dependent pass. `part` is kept for
/// symmetry with [`classic`] (both parts fade the same way).
pub fn smooth_palette(_part: Part, pic: &Picture, f: FadeC) -> [[f32; 3]; 256] {
    pic.palette
        .map(|e| e.map(|v| apply(f.kind, f.c, f64::from(v)) as f32))
}

/// The classic DAC at whole tick `tick`: the port's integer ramps.
///
/// - BEGLOGO: white before 42; `c = T − 42` to 169; the picture from 170.
/// - ENDLOGO: white before 47; `c = T − 47` to 174; the picture 175–542;
///   `c = 63 − (T − 543)` over 543–606 (`p·c/64`, truncated); black after.
pub fn classic(part: Part, pic: &Picture, tick: i64) -> [[u8; 3]; 256] {
    let map = |f: &dyn Fn(u32) -> u32| pic.palette.map(|e| e.map(|v| f(u32::from(v)) as u8));
    let fade_in = |c: i64| {
        let c = c as u32;
        map(&|v| ((128 - c) * 63 + v * c) / 128)
    };
    let (fade_in_first, held_until) = match part {
        Part::Beg => (BEG_FADE_IN, i64::MAX),
        Part::End => (END_FADE_IN, END_FADE_OUT - 1),
    };
    if tick < fade_in_first {
        [[63; 3]; 256]
    } else if tick < fade_in_first + IN_STEPS {
        fade_in(tick - fade_in_first)
    } else if tick <= held_until {
        pic.palette
    } else if tick < END_FADE_OUT + OUT_STEPS {
        let c = (OUT_STEPS - 1 - (tick - END_FADE_OUT)) as u32;
        map(&|v| v * c / 64)
    } else {
        [[0; 3]; 256]
    }
}

/// The smooth fade at real time `t` (ticks).
///
/// - BEGLOGO: `c = clamp(t − 42, 0, 128)`.
/// - ENDLOGO: fade-in `c = clamp(t − 47, 0, 128)`; held to 542; fade-out
///   `c = 64 − (t − 542)` from the held picture at 542 to black at 606
///   (ruling EL3).
pub fn smooth_c(part: Part, t: f64) -> FadeC {
    let (first, out) = match part {
        Part::Beg => (BEG_FADE_IN as f64, f64::INFINITY),
        Part::End => (END_FADE_IN as f64, (END_FADE_OUT - 1) as f64),
    };
    let held = first + IN_STEPS as f64;
    let black = out + OUT_STEPS as f64;
    let (kind, c) = if t < first {
        (Kind::White, 0.0)
    } else if t < held {
        (Kind::In, t - first)
    } else if t < out {
        (Kind::Held, IN_STEPS as f64)
    } else if t < black {
        (Kind::Out, OUT_STEPS as f64 - (t - out))
    } else {
        (Kind::Black, 0.0)
    };
    FadeC { kind, c }
}

/// The port's dump widening of a 6-bit DAC value to 8 bits:
/// `(v·259 + 33) >> 6`.
pub fn widen(v: u8) -> u8 {
    ((u32::from(v) * 259 + 33) >> 6) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::picture::{self, HEIGHT, Picture, WIDTH};
    use sha2::{Digest, Sha256};

    #[test]
    fn art_fade_is_the_dac_fade_on_white_and_black() {
        let kinds = [Kind::White, Kind::In, Kind::Held, Kind::Out, Kind::Black];
        for kind in kinds {
            for c in [0.0, 1.0, 17.5, 42.0, 63.0, 64.0, 100.0, 128.0] {
                let (k, t) = art_fade(kind, c);
                for v in [0.0, 20.0, 63.0] {
                    let mixed = k + (v / 63.0 - k) * t;
                    let want = apply(kind, c, v) / 63.0;
                    assert!((mixed - want).abs() < 1e-6, "{kind:?} c {c} v {v}");
                }
            }
        }
    }

    /// The picture through `widen(dac[index])`, as the port's `.rgb` dump.
    fn rgb_sha(pic: &Picture, dac: &[[u8; 3]; 256]) -> String {
        let mut rgb = Vec::with_capacity(WIDTH * HEIGHT * 3);
        for &i in &pic.pixels {
            rgb.extend(dac[usize::from(i)].map(widen));
        }
        Sha256::digest(&rgb)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    #[test]
    fn classic_dacs_hash_to_the_ports_rgb() {
        // `--part beglogo` (tick n = boot 404 + n) and `--block 4` (tick n =
        // boot 4317 + n), `~/.cache/srr-scratch/logos/{beg,begk,b4k}`.
        let beg = picture::beglogo().unwrap();
        for (t, want) in [
            (
                0,
                "857891706b1698637cb83d2e7a6e005c5af26909187cc1426195a088fd1e2561",
            ),
            (
                43,
                "b6fe147d33fe708952b81e31cf004141fe9c430791740de7e01bcc6f44c7c31b",
            ),
            (
                45,
                "54b03e8ed440c42c8fc577e08e72602f8ea93676be72b3d3c7e888b2c94617dc",
            ),
            (
                100,
                "f429fbb98b97f06d82330b9274f4fdb8bb003963e38adb19e02aacfe9c81261d",
            ),
            (
                170,
                "cbdc67eba977d5a58f09e5e14cfd04f04acdee716304ec3f15b830142cae1abc",
            ),
        ] {
            assert_eq!(
                rgb_sha(&beg, &classic(Part::Beg, &beg, t)),
                want,
                "BEGLOGO {t}"
            );
        }
        let end = picture::endlogo().unwrap();
        for (t, want) in [
            (
                48,
                "b3bb52bd3a8a56ab930d5f54307dfeaa67952b525051e4034bd75732bc8d6a0e",
            ),
            (
                96,
                "fb8fbf2a4401b08668adcc0edf890a46bf30e559649ec46ccf1c9823ce0f3a21",
            ),
            (
                175,
                "f2514b291f572e3dbd028cadd7b2795be972740b5466f8520b5b8da468ace94d",
            ),
            (
                543,
                "08148ee7e3a0a3a727e9af8f4d776b64b18afd0858ed2b0fb75f6cd2d7bb003b",
            ),
            (
                576,
                "755f474763bf19617724d92a227e7b04df4cbee908366571c53c3c7753c0d670",
            ),
            (
                605,
                "fec9afb531a8e036eba1d81651896e1b2c1f78b0234dbadc8e7549563f09407b",
            ),
        ] {
            assert_eq!(
                rgb_sha(&end, &classic(Part::End, &end, t)),
                want,
                "ENDLOGO {t}"
            );
        }
    }

    #[test]
    fn the_fade_boundaries() {
        const WHITE: [[u8; 3]; 256] = [[63; 3]; 256];
        const BLACK: [[u8; 3]; 256] = [[0; 3]; 256];
        let beg = picture::beglogo().unwrap();
        let b = |t| classic(Part::Beg, &beg, t);
        assert_eq!(b(41), WHITE);
        assert_eq!(b(42), WHITE);
        assert_ne!(b(43), WHITE);
        assert_eq!(b(170), beg.palette);
        assert_eq!(b(171), beg.palette);

        let end = picture::endlogo().unwrap();
        let e = |t| classic(Part::End, &end, t);
        assert_eq!(e(46), WHITE);
        assert_eq!(e(47), WHITE);
        assert_ne!(e(48), WHITE);
        assert_eq!(e(175), end.palette);
        assert_eq!(e(542), end.palette);
        assert_ne!(e(543), e(542));
        for t in 605..=607 {
            assert_eq!(e(t), BLACK, "ENDLOGO {t}");
        }

        let sb = |t| smooth_c(Part::Beg, t);
        assert_eq!(sb(42.0).c, 0.0);
        assert_eq!(sb(106.5).c, 64.5);
        assert_eq!(sb(170.0).c, 128.0);
        let se = |t| smooth_c(Part::End, t);
        assert_eq!(
            se(542.0),
            FadeC {
                kind: Kind::Out,
                c: 64.0
            }
        );
        assert_eq!(
            se(574.0),
            FadeC {
                kind: Kind::Out,
                c: 32.0
            }
        );
        assert_eq!(se(606.0).c, 0.0);
        // c 64 out is the held palette, entry for entry.
        for v in 0..=63 {
            let v = f64::from(v);
            assert_eq!(apply(Kind::Out, 64.0, v), apply(Kind::Held, 128.0, v));
        }
    }

    #[test]
    fn smooth_is_classic_unfloored_on_whole_ticks() {
        // On whole ticks inside a ramp, smooth's real entries floor to
        // classic's.
        for (part, pic) in [
            (Part::Beg, picture::beglogo().unwrap()),
            (Part::End, picture::endlogo().unwrap()),
        ] {
            for t in 0..640 {
                let dac = classic(part, &pic, t);
                let f = smooth_c(part, t as f64);
                // Smooth's fade-out runs one c above classic's (EL3).
                if f.kind == Kind::Out {
                    continue;
                }
                for (i, e) in pic.palette.iter().enumerate() {
                    for ch in 0..3 {
                        let v = apply(f.kind, f.c, f64::from(e[ch]));
                        assert_eq!(v.floor() as u8, dac[i][ch], "{part:?} {t} {i}");
                    }
                }
            }
        }
    }
}

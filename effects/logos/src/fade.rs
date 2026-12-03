//! BEGLOGO's and ENDLOGO's palette fades (spec §4.3, §4.4), GLENZ's wipe
//! fading BEGLOGO's held picture toward grey ([`Kind::Grey`], [`zoomer_classic`]),
//! and U2E's fade-in whitening JPLOGO's held picture ([`Kind::Whiten`],
//! [`whiten_classic`]).
//!
//! Adapted from the port: `SecondRealityRust/bins/secondreality/src/parts/`
//! `logo.rs` (`white_to_picture`), `beglogo.rs` (`LEAD_IN_TICKS`,
//! `FADE_FIRST_INDEX`, `FADE_STEPS`), `endlogo.rs` (`FADE_IN_FIRST_INDEX`,
//! `fade_out_step`, the gate's tick), `glenz/intro.rs` (`Zoomer::tick`'s
//! `pal2`) and `u2e.rs` (`U2e::fade_in_step`, `FADE_STEPS`). The palette is the whole 256 entries:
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
/// `zoomer2`'s fade (`ZOOMER.C:59-65`): toward grey 30 over 32 steps, on
/// entries `0..GREY_ENTRIES` only (`setpalarea(pal2,0,128)`).
pub const GREY_LEVEL: u32 = 30;
pub const GREY_STEPS: u32 = 32;
pub const GREY_ENTRIES: usize = 128;
/// U2E's fade-in (`U2E.C:285-296`): 33 steps, each adding 2 to entries
/// `WHITEN_FIRST..=WHITEN_LAST` (`fpal[3..768-6]`), clamped at 63. Entry 0 (the
/// black around JPLOGO's picture) and entries 254–255 are not touched.
pub const WHITEN_STEPS: u32 = 33;
pub const WHITEN_FIRST: usize = 1;
pub const WHITEN_LAST: usize = 253;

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
    /// GLENZ's wipe over the held picture: `(v·(32 − c) + 30·c)/32`, the
    /// picture at c 0, grey 30 at 32, on entries 0–127 (entries 128–255 keep
    /// the picture's colour).
    Grey,
    /// U2E's fade-in over JPLOGO's held picture: `min(63, v + 2c)`, the
    /// picture at c 0, white from c 31.5 (every entry is ≥ 0); classic's step
    /// c shows at U2E's tick c, 0 to 33.
    Whiten,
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
        Kind::Grey => {
            let c = c.clamp(0.0, f64::from(GREY_STEPS));
            (v * (f64::from(GREY_STEPS) - c) + f64::from(GREY_LEVEL) * c) / f64::from(GREY_STEPS)
        }
        Kind::Whiten => (v + 2.0 * c.clamp(0.0, f64::from(WHITEN_STEPS))).min(63.0),
    }
}

/// The fade as an affine map of a display (sRGB-encoded) value: `(k, t)`
/// with `out = mix(k, v, t)`, `k` the colour faded toward (0 black, 1 white)
/// and `t` how much of the picture shows. For a palette entry `v` (6-bit)
/// this is [`apply`]: `mix(k, v/63, t) = apply(kind, c, v)/63`. Replacement
/// art, which has no palette, fades by this map, then [`art_add`].
pub fn art_fade(kind: Kind, c: f64) -> (f64, f64) {
    match kind {
        Kind::White => (1.0, 0.0),
        Kind::In => (1.0, c / 128.0),
        Kind::Held => (0.0, 1.0),
        Kind::Out => (0.0, c / 64.0),
        Kind::Black => (0.0, 0.0),
        Kind::Grey => {
            let c = c.clamp(0.0, f64::from(GREY_STEPS));
            (
                f64::from(GREY_LEVEL) / 63.0,
                1.0 - c / f64::from(GREY_STEPS),
            )
        }
        Kind::Whiten => (0.0, 1.0),
    }
}

/// What the fade adds to a display value after [`art_fade`]'s map, clamped at
/// 1: `out = min(1, mix(k, v, t) + add)`. Only [`Kind::Whiten`] adds, `2c/63`,
/// so for a palette entry `v` (6-bit) `min(1, v/63 + 2c/63) = apply(Whiten, c,
/// v)/63`.
pub fn art_add(kind: Kind, c: f64) -> f64 {
    match kind {
        Kind::Whiten => 2.0 * c.clamp(0.0, f64::from(WHITEN_STEPS)) / 63.0,
        _ => 0.0,
    }
}

/// The picture's palette under the smooth fade `f`, real 6-bit values: the
/// palette the picture is decoded through (both parts fade the same way).
/// [`Kind::Grey`] leaves entries 128–255 as they are, as `zoomer2` does;
/// [`Kind::Whiten`] leaves 254–255 and whitens entry 0 with the rest: in JPLOGO's
/// whole painting, which smooth decodes, index 0 is the strip's 64 (`jplogo_strip`
/// remaps it), a picture pixel, and the black stage around the picture is not
/// drawn from this palette.
pub fn smooth_palette(pic: &Picture, f: FadeC) -> [[f32; 3]; 256] {
    std::array::from_fn(|i| {
        let e = pic.palette[i];
        let kept = match f.kind {
            Kind::Grey => i >= GREY_ENTRIES,
            Kind::Whiten => i > WHITEN_LAST,
            _ => false,
        };
        if kept {
            e.map(f32::from)
        } else {
            e.map(|v| apply(f.kind, f.c, f64::from(v)) as f32)
        }
    })
}

/// `zoomer2`'s `pal2` at its step `c` (0..=32, the body's `frame`, capped) over the DAC
/// `dac`: entries 0–127 `(v·(32 − c) + 30·c) >> 5`, entries 128–255 unchanged (the port's
/// `Zoomer::tick`, `glenz/intro.rs`). At c 0 it is `dac` itself.
pub fn zoomer_classic(dac: &[[u8; 3]; 256], c: u32) -> [[u8; 3]; 256] {
    let c = c.min(GREY_STEPS);
    let b = GREY_STEPS - c;
    std::array::from_fn(|i| {
        if i < GREY_ENTRIES {
            dac[i].map(|v| ((u32::from(v) * b + GREY_LEVEL * c) >> 5) as u8)
        } else {
            dac[i]
        }
    })
}

/// U2E's fade-in at step `n` (0..=33, capped) over the DAC `dac` (`U2E.C:285-296`, the port's
/// `U2e::fade_in_step`): entries 1–253 `min(63, v + 2n)`, entries 0, 254 and 255 unchanged.
/// At n 0 it is `dac` itself.
pub fn whiten_classic(dac: &[[u8; 3]; 256], n: u32) -> [[u8; 3]; 256] {
    let add = 2 * n.min(WHITEN_STEPS);
    std::array::from_fn(|i| {
        if (WHITEN_FIRST..=WHITEN_LAST).contains(&i) {
            dac[i].map(|v| (u32::from(v) + add).min(63) as u8)
        } else {
            dac[i]
        }
    })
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
///   `c = 64 − (t − 542)` from the held picture at 542 to black at 606, one
///   `c` above classic's, so the fade starts from the held picture.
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::picture::{self, HEIGHT, Picture, WIDTH};
    use srr_gpu::golden::sha256_hex;

    #[test]
    fn art_fade_is_the_dac_fade_on_white_and_black() {
        let kinds = [
            Kind::White,
            Kind::In,
            Kind::Held,
            Kind::Out,
            Kind::Black,
            Kind::Grey,
            Kind::Whiten,
        ];
        for kind in kinds {
            for c in [0.0, 1.0, 17.5, 31.5, 33.0, 42.0, 63.0, 64.0, 100.0, 128.0] {
                let (k, t) = art_fade(kind, c);
                let add = art_add(kind, c);
                for v in [0.0, 20.0, 41.25, 63.0] {
                    let mut mixed = k + (v / 63.0 - k) * t;
                    if add > 0.0 {
                        mixed = (mixed + add).min(1.0);
                    }
                    let want = apply(kind, c, v) / 63.0;
                    assert!((mixed - want).abs() < 1e-6, "{kind:?} c {c} v {v}");
                }
            }
        }
    }

    /// GLENZ's grey: at whole steps the real fade floors to `zoomer2`'s integers, entries
    /// 128–255 keep their colour in both, step 0 is the picture and 32 grey 30.
    #[test]
    fn the_grey_fade_is_zoomer2s() {
        let beg = picture::beglogo().unwrap();
        assert_eq!(zoomer_classic(&beg.palette, 0), beg.palette);
        let full = zoomer_classic(&beg.palette, 32);
        assert!(full[..GREY_ENTRIES].iter().all(|e| *e == [30; 3]));
        assert_eq!(full[GREY_ENTRIES..], beg.palette[GREY_ENTRIES..]);
        assert_eq!(zoomer_classic(&beg.palette, 40), full);
        let mut dac = beg.palette;
        dac[200] = [1, 2, 3];
        dac[5] = [63, 0, 17];
        for c in 0..=32u32 {
            let classic = zoomer_classic(&dac, c);
            assert_eq!(classic[200], [1, 2, 3]);
            assert_eq!(
                classic[5],
                [63u32, 0, 17].map(|v| ((v * (32 - c) + 30 * c) >> 5) as u8)
            );
            let mut pic = beg.clone();
            pic.palette = dac;
            let smooth = smooth_palette(
                &pic,
                FadeC {
                    kind: Kind::Grey,
                    c: f64::from(c),
                },
            );
            for (i, e) in smooth.iter().enumerate() {
                for ch in 0..3 {
                    assert_eq!(e[ch].floor() as u8, classic[i][ch], "c {c} entry {i}");
                }
            }
        }
    }

    /// U2E's fade-in: at whole steps the real fade floors to the port's integers on entries
    /// 1–253; entry 0 and 254–255 keep their colour in classic; step 0 is the DAC, and from
    /// step 32 every whitened entry is 63 (33 is 32).
    #[test]
    fn the_whitening_is_u2es_fade_in() {
        let jp = picture::jplogo_strip().unwrap();
        assert_eq!(whiten_classic(&jp.palette, 0), jp.palette);
        let mut dac = jp.palette;
        dac[0] = [5, 6, 7];
        dac[254] = [1, 2, 3];
        dac[255] = [9, 9, 9];
        dac[200] = [0, 10, 62];
        for n in 0..=40u32 {
            let classic = whiten_classic(&dac, n);
            assert_eq!(classic[0], [5, 6, 7]);
            assert_eq!(classic[254], [1, 2, 3]);
            assert_eq!(classic[255], [9, 9, 9]);
            let add = 2 * n.min(33);
            assert_eq!(
                classic[200],
                [0u32, 10, 62].map(|v| (v + add).min(63) as u8)
            );
            if n >= 32 {
                assert!(classic[1..=253].iter().all(|e| *e == [63; 3]), "step {n}");
            }
            let mut pic = jp.clone();
            pic.palette = dac;
            let smooth = smooth_palette(
                &pic,
                FadeC {
                    kind: Kind::Whiten,
                    c: f64::from(n),
                },
            );
            for (i, e) in smooth.iter().enumerate().skip(1) {
                for ch in 0..3 {
                    assert_eq!(e[ch].floor() as u8, classic[i][ch], "step {n} entry {i}");
                }
            }
            // Smooth whitens entry 0 too: in the whole painting it is a picture pixel.
            assert_eq!(smooth[0][0], (5.0 + add as f32).min(63.0));
        }
        assert_eq!(whiten_classic(&dac, 40), whiten_classic(&dac, 33));
    }

    /// The picture through `widen6(dac[index])`, as the port's `.rgb` dump.
    fn rgb_sha(pic: &Picture, dac: &[[u8; 3]; 256]) -> String {
        let mut rgb = Vec::with_capacity(WIDTH * HEIGHT * 3);
        for &i in &pic.pixels {
            rgb.extend(dac[usize::from(i)].map(srr_gpu::srgb::widen6));
        }
        sha256_hex(&rgb)
    }

    #[test]
    fn classic_dacs_hash_to_the_ports_rgb() {
        // The port's `--part beglogo` (tick n = boot 404 + n) and `--block 4`
        // (tick n = boot 4317 + n) frame dumps.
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
                // Smooth's fade-out runs one c above classic's.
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

//! LNS&ZOOM's times (spec §3): tick T is the port's `--part lnszoom` frame
//! index T.

/// The part's length: 3,196 ticks (45.60 s). Its last frame (white) holds.
pub const DURATION_TICKS: f64 = 3196.0;
/// The first lens frame (path frame 0): the tick after the 48:44 gate.
pub const LENS_START: i64 = 474;
/// The first rotozoomer frame (path frame 0).
pub const ROT_START: i64 = 1196;

/// The wipe's frames: from 34 the whole picture is shown.
const WIPE_END: i64 = 34;
/// `MAIN.C:144`: the lens's 715 frames.
const LENS_FRAMES: i64 = 715;
/// 1195: `inittwk` clears the screen and the palette.
const CLEAR_TICK: i64 = ROT_START - 1;
/// `MAIN.C:211`: the rotozoomer's 2,000 frames.
const ROT_FRAMES: i64 = 2000;

/// What the screen shows at a whole tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// All index 0 (tick 0, 1195, and before the part).
    Black,
    /// The wipe after `n` frames (1–33).
    Wipe { n: u32 },
    /// The whole picture.
    Face,
    /// The lens at path frame `f` (0–714).
    Lens { f: u32 },
    /// The rotozoomer at path frame `k` (0–1999); 1999 holds after the end.
    Rot { k: u32 },
}

/// The phase at whole tick `tick`.
pub fn phase_at(tick: i64) -> Phase {
    match tick {
        i64::MIN..=0 => Phase::Black,
        1..WIPE_END => Phase::Wipe { n: tick as u32 },
        WIPE_END..LENS_START => Phase::Face,
        t if t < LENS_START + LENS_FRAMES => Phase::Lens {
            f: (t - LENS_START) as u32,
        },
        t if t < CLEAR_TICK => Phase::Face,
        CLEAR_TICK => Phase::Black,
        t => Phase::Rot {
            k: (t - ROT_START).min(ROT_FRAMES - 1) as u32,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_phases_fall_on_their_ticks() {
        let cases = [
            (-5, Phase::Black),
            (0, Phase::Black),
            (1, Phase::Wipe { n: 1 }),
            (33, Phase::Wipe { n: 33 }),
            (34, Phase::Face),
            (473, Phase::Face),
            (474, Phase::Lens { f: 0 }),
            (1188, Phase::Lens { f: 714 }),
            (1189, Phase::Face),
            (1194, Phase::Face),
            (1195, Phase::Black),
            (1196, Phase::Rot { k: 0 }),
            (3195, Phase::Rot { k: 1999 }),
            (4000, Phase::Rot { k: 1999 }),
        ];
        for (tick, want) in cases {
            assert_eq!(phase_at(tick), want, "tick {tick}");
        }
        assert_eq!(DURATION_TICKS, 3196.0);
        assert_eq!((LENS_START, ROT_START), (474, 1196));
    }
}

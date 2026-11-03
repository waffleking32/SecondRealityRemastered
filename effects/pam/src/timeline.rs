//! PAM's timeline (spec §3, §4.4, §4.5): t is the effect tick, block-1 boot
//! − 7508.
//!
//! Adapted from the port: `SecondRealityRust/bins/secondreality/src/parts/pam.rs`
//! (`TICKS_PER_STEP`, `DRAWN_FRAMES`, `LOOP_STEPS`, `step`), measured on its
//! block-1 dumps.

/// MUSIC0 first publishes (13, 1) and `dis_sync()` reaches 10: the setup
/// (copy 63, the mode set's clear) shows from here.
pub const GATE: i64 = 196;
/// Step 1 draws frame 0, four copper frames after the gate.
pub const FIRST_DRAW: i64 = 200;
/// `OUTTAA.C:48` `while(frame_count<4)`: four ticks a step.
pub const STEP: i64 = 4;
/// The frames the loop draws (`OUTTAA.C:49`).
pub const FRAMES: usize = 40;
/// Copy 63 (`wfade[41]`) shows from here: flat white to the end.
pub const WHITE_FROM: i64 = 361;
/// The part's length: 377 ticks; BEGLOGO's tick 0 is this one.
pub const DURATION_TICKS: f64 = 377.0;

/// The frame classic shows at whole tick `tick`: none before 200 (the hold,
/// and the cleared page 196–199), else min(39, ⌊(tick − 200)/4⌋).
pub fn classic_frame(tick: i64) -> Option<usize> {
    (tick >= FIRST_DRAW).then(|| (((tick - FIRST_DRAW) / STEP) as usize).min(FRAMES - 1))
}

/// Smooth's frame position φ(t) = clamp((t − 201)/4, 0, 40): frame k exactly
/// at t = 201 + 4k, the tick its wash knot lands on.
pub fn phi(t: f64) -> f64 {
    ((t - (FIRST_DRAW + 1) as f64) / STEP as f64).clamp(0.0, FRAMES as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_constants_are_the_ports() {
        assert_eq!(GATE, 196);
        assert_eq!(FIRST_DRAW, GATE + STEP);
        // Step f draws frame f − 1 at 200 + 4(f − 1): step 40 at 356.
        assert_eq!(FIRST_DRAW + STEP * (FRAMES as i64 - 1), 356);
        // Step 41's copy shows the tick after it.
        assert_eq!(FIRST_DRAW + STEP * 40 + 1, WHITE_FROM);
        // Step 45 at 376 is the last tick.
        assert_eq!((FIRST_DRAW + STEP * 44 + 1) as f64, DURATION_TICKS);
    }

    #[test]
    fn classic_frames_land_every_four_ticks() {
        assert_eq!(classic_frame(0), None);
        assert_eq!(classic_frame(195), None);
        assert_eq!(classic_frame(196), None);
        assert_eq!(classic_frame(199), None);
        assert_eq!(classic_frame(200), Some(0));
        assert_eq!(classic_frame(203), Some(0));
        assert_eq!(classic_frame(204), Some(1));
        assert_eq!(classic_frame(355), Some(38));
        for t in 356..=376 {
            assert_eq!(classic_frame(t), Some(39), "tick {t}");
        }
    }

    #[test]
    fn phi_is_aligned_with_the_wash_knots() {
        assert_eq!(phi(0.0), 0.0);
        assert_eq!(phi(196.0), 0.0);
        assert_eq!(phi(201.0), 0.0);
        assert_eq!(phi(203.0), 0.5);
        assert_eq!(phi(205.0), 1.0);
        assert_eq!(phi(261.0), 15.0);
        assert_eq!(phi(357.0), 39.0);
        assert_eq!(phi(361.0), 40.0);
        assert_eq!(phi(376.0), 40.0);
    }
}

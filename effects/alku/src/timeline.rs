//! ALKU's timeline (spec §3 and §4.5): constants only, measured from the port's
//! `--part alku` dumps. Ticks count from the part's start, t = boot − 404.
//!
//! Adapted from the port's `bins/secondreality/src/parts/alku.rs` (the card fades,
//! `dofade_step`, the pan and the batch fades), restated as pure functions of time.

use srr_core::Style;

/// The three cards' gates G: the tick the text is drawn, palette still black.
pub const CARD_GATES: [i64; 3] = [1135, 1696, 2124];
/// A card's fade-in runs over [G + 1, G + 64] (step a = t − G − 1).
pub const CARD_FADE_IN: i64 = 1;
/// A card's fade-out starts at G + 365 (step a = t − G − 365, a = 0 is the flash).
pub const CARD_FADE_OUT: i64 = 365;
/// A card is black, its text cleared, from G + 427.
pub const CARD_END: i64 = 427;
/// P: the picture's fade, step k = t − P (0–128), and the pan's origin.
pub const PICTURE: i64 = 2669;
/// The picture's fade has 128 steps.
pub const PICTURE_STEPS: i64 = 128;
/// The pan moves one whole pixel every 9 ticks.
pub const PAN_TICKS: i64 = 9;
/// The pan's last column offset: U2A's page, where ALKU hands over.
pub const PAN_MAX: i64 = landscape::panorama::U2A_COLUMN as i64;
/// Batch n's text fade-in, step j = t − S_in (0–64).
pub const S_IN: [i64; 4] = [3398, 3956, 4514, 5072];
/// How long a batch is held before its fade-out.
pub const HOLD: i64 = 279;
/// Batch n's fade-out, step j = 64 − (t − S_out); invisible from S_out + 64.
pub const S_OUT: [i64; 4] = [
    S_IN[0] + HOLD,
    S_IN[1] + HOLD,
    S_IN[2] + HOLD,
    S_IN[3] + HOLD,
];
/// The text fades have 64 steps.
pub const TEXT_STEPS: i64 = 64;
/// The pan's last step, o = 320; the frame holds from here.
pub const END: i64 = 5549;
/// The effect's duration (79.22 s); U2A starts at 5552.
pub const DURATION_TICKS: f64 = 5552.0;

/// What ALKU shows at a time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AlkuState {
    Black,
    /// Card `card` (0–2). `a6` is classic's fade step (0–63); `f` is the fade in
    /// display units, 0–1: in classic it is a/64 (fading in) or (64 − a)/64 (fading
    /// out), in smooth it is linear and has no flash.
    Card {
        card: usize,
        a6: u32,
        f: f32,
        fading_out: bool,
    },
    /// The landscape at pan `o` (whole in classic), picture fade step `k` (0–128,
    /// from ⌊t⌋ in both styles) and `fade` (k/128 in classic, linear in smooth).
    /// `text` is the visible batch: (n, j from ⌊t⌋, f_t: j/64 in classic, linear in
    /// smooth). `clock` is the landscape clock smooth's stars twinkle on, in
    /// ticks (`landscape::stars::ALKU_CLOCK` + t).
    Landscape {
        o: f32,
        k: u32,
        fade: f32,
        text: Option<(usize, u32, f32)>,
        clock: f64,
    },
}

/// The state at `ticks` (spec §4.5). Classic takes everything from ⌊t⌋. Smooth's pan
/// and fades are continuous. `ticks` is clamped to [0, `END`], so the frame holds
/// after the pan's last step; a non-finite `ticks` is taken as 0.
pub fn at(ticks: f64, style: Style) -> AlkuState {
    let ticks = if ticks.is_finite() { ticks } else { 0.0 };
    let t = ticks.clamp(0.0, END as f64);
    let whole = t.floor() as i64;
    // Classic phases on the whole tick; smooth on t itself. Every boundary is a whole
    // tick, so the two agree on the phase at every t, except t in (S_out + 64,
    // S_out + 65): smooth has no text there, and classic's is at j = 0, invisible.
    let phase_t = match style {
        Style::Classic => whole as f64,
        Style::Smooth => t,
    };

    for (card, &g) in CARD_GATES.iter().enumerate() {
        if phase_t >= g as f64 && phase_t < (g + CARD_END) as f64 {
            let fading_out = whole >= g + CARD_FADE_OUT;
            let a6 = if fading_out {
                whole - (g + CARD_FADE_OUT)
            } else {
                (whole - (g + CARD_FADE_IN)).clamp(0, 63)
            } as u32;
            let f = match style {
                Style::Classic => {
                    if fading_out {
                        (64 - a6) as f32 / 64.0
                    } else {
                        a6 as f32 / 64.0
                    }
                }
                Style::Smooth => {
                    let out = (g + CARD_FADE_OUT) as f64;
                    if t < out {
                        ((t - (g + CARD_FADE_IN) as f64) / 63.0).clamp(0.0, 1.0) as f32
                    } else {
                        (((g + CARD_END) as f64 - t) / (CARD_END - CARD_FADE_OUT) as f64)
                            .clamp(0.0, 1.0) as f32
                    }
                }
            };
            return AlkuState::Card {
                card,
                a6,
                f,
                fading_out,
            };
        }
    }

    if phase_t < PICTURE as f64 {
        return AlkuState::Black;
    }

    let since = whole - PICTURE;
    let k = since.clamp(0, PICTURE_STEPS) as u32;
    let (o, fade) = match style {
        Style::Classic => (
            (since / PAN_TICKS).clamp(0, PAN_MAX) as f32,
            k as f32 / PICTURE_STEPS as f32,
        ),
        Style::Smooth => {
            let s = t - PICTURE as f64;
            (
                (s / PAN_TICKS as f64).clamp(0.0, PAN_MAX as f64) as f32,
                (s / PICTURE_STEPS as f64).clamp(0.0, 1.0) as f32,
            )
        }
    };

    let text = (0..S_IN.len()).find_map(|n| {
        let (s_in, s_out) = (S_IN[n], S_OUT[n]);
        if phase_t < s_in as f64 || phase_t > (s_out + TEXT_STEPS) as f64 {
            return None;
        }
        let j = if whole < s_out {
            (whole - s_in).clamp(0, TEXT_STEPS)
        } else {
            (TEXT_STEPS - (whole - s_out)).clamp(0, TEXT_STEPS)
        } as u32;
        let f_t = match style {
            Style::Classic => j as f32 / TEXT_STEPS as f32,
            Style::Smooth => {
                let steps = TEXT_STEPS as f64;
                if t < s_out as f64 {
                    ((t - s_in as f64) / steps).clamp(0.0, 1.0) as f32
                } else {
                    (1.0 - (t - s_out as f64) / steps).clamp(0.0, 1.0) as f32
                }
            }
        };
        Some((n, j, f_t))
    });

    AlkuState::Landscape {
        o,
        k,
        fade,
        text,
        clock: landscape::stars::ALKU_CLOCK + t,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(t: f64, style: Style) -> (usize, u32, f32, bool) {
        match at(t, style) {
            AlkuState::Card {
                card,
                a6,
                f,
                fading_out,
            } => (card, a6, f, fading_out),
            other => panic!("{t}: {other:?}"),
        }
    }

    fn land(t: f64, style: Style) -> (f32, u32, f32, Option<(usize, u32, f32)>) {
        match at(t, style) {
            AlkuState::Landscape {
                o, k, fade, text, ..
            } => (o, k, fade, text),
            other => panic!("{t}: {other:?}"),
        }
    }

    /// The batches' fade-ins, literally (spec §3): nothing else pins S_IN[1..3].
    #[test]
    fn the_batches_start_on_the_ports_ticks() {
        assert_eq!(S_IN, [3398, 3956, 4514, 5072]);
        assert_eq!(S_OUT, [3677, 4235, 4793, 5351]);
    }

    #[test]
    fn a_non_finite_time_is_the_start() {
        for style in Style::ALL {
            for t in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
                assert_eq!(at(t, style), AlkuState::Black, "{t}");
            }
        }
    }

    #[test]
    fn the_phases_land_on_the_ports_ticks() {
        for style in Style::ALL {
            assert_eq!(at(1134.9, style), AlkuState::Black);
            assert_eq!(card(1135.0, style).0, 0);
            assert_eq!(card(1561.9, style).0, 0);
            assert_eq!(at(1562.0, style), AlkuState::Black);
            assert_eq!(card(1696.0, style).0, 1);
            assert_eq!(card(2122.0, style).0, 1);
            assert_eq!(at(2123.0, style), AlkuState::Black);
            assert_eq!(card(2124.0, style).0, 2);
            assert_eq!(card(2550.0, style).0, 2);
            assert_eq!(at(2551.0, style), AlkuState::Black);
            assert_eq!(at(2668.0, style), AlkuState::Black);
            assert!(matches!(at(2669.0, style), AlkuState::Landscape { .. }));
            assert_eq!(at(6000.0, style), at(5549.0, style));
            assert_eq!(at(-5.0, style), AlkuState::Black);
        }

        // Card 1: black at its gate, first light at 1138 (a = 2), the flash at 1500.
        assert_eq!(card(1135.0, Style::Classic).1, 0);
        assert_eq!(card(1138.0, Style::Classic).1, 2);
        assert_eq!(card(1199.0, Style::Classic).1, 63);
        assert_eq!(card(1499.0, Style::Classic), (0, 63, 63.0 / 64.0, false));
        assert_eq!(card(1500.0, Style::Classic), (0, 0, 1.0, true));
        assert_eq!(card(1561.0, Style::Classic).1, 61);

        // The picture: k(2671) = 2, k(2797) = 128; the pan.
        assert_eq!(land(2671.0, Style::Classic).1, 2);
        assert_eq!(land(2797.0, Style::Classic).1, 128);
        assert_eq!(land(2677.0, Style::Classic).0, 0.0);
        assert_eq!(land(2678.0, Style::Classic).0, 1.0);
        assert_eq!(land(5548.0, Style::Classic).0, 319.0);
        assert_eq!(land(5549.0, Style::Classic).0, 320.0);
        assert_eq!(land(5549.0, Style::Smooth).0, 320.0);

        // The batches: j(S_in + 64) = 64, j(S_out + 64) = 0, gone after.
        for n in 0..4 {
            assert_eq!(land((S_IN[n] - 1) as f64, Style::Classic).3, None);
            assert_eq!(land(S_IN[n] as f64, Style::Classic).3, Some((n, 0, 0.0)));
            assert_eq!(
                land((S_IN[n] + 64) as f64, Style::Classic).3,
                Some((n, 64, 1.0))
            );
            assert_eq!(land((S_OUT[n] - 1) as f64, Style::Classic).3.unwrap().1, 64);
            assert_eq!(land(S_OUT[n] as f64, Style::Classic).3.unwrap().1, 64);
            assert_eq!(
                land((S_OUT[n] + 64) as f64, Style::Classic).3,
                Some((n, 0, 0.0))
            );
            assert_eq!(land((S_OUT[n] + 65) as f64, Style::Classic).3, None);
        }
        assert_eq!(land(5549.0, Style::Classic).3, None);
    }

    #[test]
    fn smooth_is_continuous_and_meets_classic_on_the_steps() {
        // At every pan step tick, smooth's o is classic's.
        for n in 0..=PAN_MAX {
            let t = (PICTURE + PAN_TICKS * n) as f64;
            if t > END as f64 {
                break;
            }
            assert_eq!(land(t, Style::Smooth).0, land(t, Style::Classic).0, "{t}");
        }
        // It leads classic by under a pixel, and never jumps.
        let mut prev = land(PICTURE as f64, Style::Smooth).0;
        let mut t = PICTURE as f64;
        while t <= END as f64 {
            let (o, ..) = land(t, Style::Smooth);
            let (oc, ..) = land(t, Style::Classic);
            assert!(o >= oc && o - oc < 1.0, "{t}: {o} vs {oc}");
            assert!((o - prev).abs() < 0.1, "{t}");
            prev = o;
            t += 0.25;
        }
        // Smooth's card fade has no flash; it is continuous through the fade-out.
        let (.., f_hold, _) = card(1499.9, Style::Smooth);
        let (.., f_out, out) = card(1500.0, Style::Smooth);
        assert!(out && f_out <= f_hold && (f_hold - f_out) < 0.01);
        assert_eq!(card(1135.0, Style::Smooth).2, 0.0);
        assert_eq!(card(1199.0, Style::Smooth).2, 1.0);
        // The text fades are linear and meet at S_out.
        let (.., text) = land(S_IN[0] as f64 + 32.0, Style::Smooth);
        assert_eq!(text, Some((0, 32, 0.5)));
        let (.., text) = land(S_OUT[0] as f64 + 16.0, Style::Smooth);
        assert_eq!(text, Some((0, 48, 0.75)));
    }
}

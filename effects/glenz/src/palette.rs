//! The low palette (`pal`, DAC entries 0–15) by display frame, and the glass
//! groups' bases (spec §4.5 "Colours", "The low palette, by frame").
//!
//! Adapted from the port's `bins/secondreality/src/parts/glenz/poly.rs`
//! (`ColourState::visible_face`'s base, `VEC.ASM:430-505`) and `mod.rs`
//! (`upload_low_palette`: surface N shows `pal` after frame N − 1, A36).

use srr_core::Style;

use crate::physics::{self, MainFrame};
use crate::plate;

/// `FC.UH`'s entries 0–15: `backpal` during the plate.
pub fn picture_backpal() -> [[u8; 3]; 16] {
    // The palette's first 48 bytes, without decoding the pixels.
    std::array::from_fn(|i| {
        let at = plate::PALETTE_AT + 3 * i;
        [plate::FC_UH[at], plate::FC_UH[at + 1], plate::FC_UH[at + 2]]
    })
}

/// The frame-786 rebuild of `backpal` (`MAIN.C:557-584`), the red ramp.
pub fn rebuilt_backpal() -> [[u8; 3]; 16] {
    std::array::from_fn(physics::rebuilt_backpal)
}

/// The first fade's last lit display frame plus one: `b = (765 − F)/64`.
const FADE1_END: f64 = 765.0;
/// The rebuilt palette first shows at display frame 791 (`pal = backpal`
/// at frame 790).
pub(crate) const REBUILT_FROM: f64 = 791.0;
/// The second fade: `b = (2134 − F)/64`.
const FADE2_END: f64 = 2134.0;

/// The fade factor `clamp(end − f, 0, 64)/64`.
fn factor(end: f64, f: f64) -> f64 {
    (end - f).clamp(0.0, 64.0) / 64.0
}

/// Smooth's fade factor of the low palette at display frame `f` and the
/// palette it scales: the picture's until frame 791, the rebuilt one after.
pub(crate) fn smooth_fade(f: f64) -> (f64, [[u8; 3]; 16]) {
    if f < REBUILT_FROM {
        (factor(FADE1_END, f), picture_backpal())
    } else {
        (factor(FADE2_END, f), rebuilt_backpal())
    }
}

/// The `pal` shown at display frame `f`: frame `⌊f⌋ − 1`'s `pal`. Classic
/// takes the replay's integer entries; smooth the continuous fades,
/// `clamp(765 − f, 0, 64)/64` of the picture's palette until frame 791, then
/// `clamp(2134 − f, 0, 64)/64` of the rebuilt one (the lag folded in).
pub fn low_pal(frames: &[MainFrame], f: f64, style: Style) -> [[f32; 3]; 16] {
    match style {
        Style::Classic => {
            let k = (f.floor() - 1.0).clamp(0.0, (frames.len() - 1) as f64) as usize;
            frames[k].pal.map(|rgb| rgb.map(f32::from))
        }
        Style::Smooth => {
            let (b, pal) = smooth_fade(f);
            pal.map(|rgb| rgb.map(|c| (f64::from(c) * b) as f32))
        }
    }
}

/// `test bp,2` (`VEC.ASM:472-480`): bit 1 of the colour word.
fn blue(word: u16) -> bool {
    word & 2 != 0
}

/// A visible face's group base: `(R₀, shade/2, shade)` for a bit-1 word,
/// else grey `(shade, shade, shade)`; R₀ is 7 at `lightshift` 9, else 10.
/// The source's `shade >> 1` is this G floored: classic callers floor G
/// themselves (the timeline does); smooth keeps the fraction.
pub fn base(word: u16, shade: f64, lightshift: i16) -> [f32; 3] {
    let shade = shade as f32;
    if blue(word) {
        let r = if lightshift == 9 { 7.0 } else { 10.0 };
        [r, shade / 2.0, shade]
    } else {
        [shade; 3]
    }
}

/// A freshly allocated slot's base: `(16 − slot/2, 0, 0)` for a bit-1 word,
/// else black (the allocation scan's leavings in CL, and shade 0).
pub fn fresh_base(word: u16, slot: u8) -> [f32; 3] {
    if blue(word) {
        [f32::from(16 - slot / 2), 0.0, 0.0]
    } else {
        [0.0; 3]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::{replay, tests::FC_BACKPAL};

    fn f32s(pal: [[u8; 3]; 16]) -> [[f32; 3]; 16] {
        pal.map(|rgb| rgb.map(f32::from))
    }

    #[test]
    fn the_picture_palette_is_fc_uhs_first_16() {
        assert_eq!(picture_backpal(), FC_BACKPAL);
    }

    #[test]
    fn the_rebuilt_palette_is_the_red_ramp() {
        let rebuilt = rebuilt_backpal();
        assert_eq!(rebuilt[0], [0, 0, 0]);
        assert_eq!(rebuilt[1], [10, 0, 0]);
        assert_eq!(rebuilt[7], [60, 0, 0]);
        assert_eq!(rebuilt[8], [16, 16, 16]);
        assert_eq!(rebuilt[14], [63, 16, 16]);
    }

    #[test]
    fn the_low_palette_lags_a_frame() {
        let frames = replay(picture_backpal());
        let classic = |f: f64| low_pal(&frames, f, Style::Classic);
        assert_eq!(classic(701.0), f32s(picture_backpal()));
        assert_eq!(classic(702.0)[1], [12.0, 8.0, 12.0]);
        assert_eq!(classic(765.0), [[0.0; 3]; 16]);
        assert_eq!(classic(791.0), f32s(rebuilt_backpal()));
        assert_eq!(classic(2134.0)[7], [0.0; 3]);
        // 60·1/64 truncates to 0.
        assert_eq!(classic(2133.0)[7], [0.0; 3]);
        // Classic steps on whole frames.
        assert_eq!(classic(702.9), classic(702.0));
    }

    #[test]
    fn the_smooth_low_palette_fades_continuously() {
        let frames = replay(picture_backpal());
        let smooth = |f: f64| low_pal(&frames, f, Style::Smooth);
        assert_eq!(smooth(701.0), f32s(picture_backpal()));
        assert_eq!(smooth(733.0)[1], [6.5, 4.5, 6.5]);
        assert_eq!(smooth(765.0), [[0.0; 3]; 16]);
        assert_eq!(smooth(790.5), [[0.0; 3]; 16]);
        assert_eq!(smooth(791.0), f32s(rebuilt_backpal()));
        assert_eq!(smooth(2102.0)[7], [30.0, 0.0, 0.0]);
        assert_eq!(smooth(2134.0), [[0.0; 3]; 16]);
        let mid = smooth(733.5)[1][0];
        assert!(mid < 6.5 && mid > 6.5 - 13.0 / 64.0, "{mid}");
    }

    #[test]
    fn a_group_is_the_face_over_a_quarter_of_the_background() {
        assert_eq!(base(0x4002, 40.0, 9), [7.0, 20.0, 40.0]);
        assert_eq!(base(0x4004, 40.0, 9), [40.0, 40.0, 40.0]);
        assert_eq!(base(0x4002, 40.0, 10), [10.0, 20.0, 40.0]);
        assert_eq!(fresh_base(0x4002, 2), [15.0, 0.0, 0.0]);
        assert_eq!(fresh_base(0x4002, 30), [1.0, 0.0, 0.0]);
        assert_eq!(fresh_base(0x4004, 2), [0.0, 0.0, 0.0]);
    }
}

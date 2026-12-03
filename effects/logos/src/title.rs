//! BEGLOGO's finished title picture, for the part after it: GLENZ holds the picture BEGLOGO
//! leaves on screen while it waits for its music, then closes its wipe over it while
//! `zoomer2` fades the picture's palette toward grey (`ZOOMER.C:18-81`; the port's
//! `glenz/intro.rs`, `Zoomer`, over the screen and DAC BEGLOGO hands on).
//!
//! [`TitlePicture`] is BEGLOGO's own picture pass ([`LogoPass`]) and timeline, built exactly
//! as [`Logo::beglogo`](crate::Logo::beglogo) builds them (with the bundled replacement art,
//! if any), drawing BEGLOGO's state at its last tick. At grey step 0 its frame is BEGLOGO's last
//! frame, pixel for pixel; whatever BEGLOGO draws (its pixels, its art, its framing in any
//! shape) this draws too.

use srr_core::{Framing, Style};
use srr_gpu::{Gpu, Target};

use crate::effect::picture_pass;
use crate::fade::{self, FadeC, Kind as FadeKind};
use crate::pass::LogoPass;
use crate::timeline::{Kind, LogoState, PictureFade, Timeline};

/// BEGLOGO's held title picture, in one style, under `zoomer2`'s grey fade.
pub struct TitlePicture {
    style: Style,
    timeline: Timeline,
    pass: LogoPass,
}

impl TitlePicture {
    /// BEGLOGO's picture pass for `style`: the picture decoded and uploaded, and in smooth
    /// its picture decoded through the enhancer (or the replacement art loaded), as
    /// BEGLOGO's own construction.
    pub fn new(gpu: &Gpu, style: Style) -> TitlePicture {
        let (timeline, pass) = picture_pass(gpu, Kind::Beg, style);
        TitlePicture {
            style,
            timeline,
            pass,
        }
    }

    /// The palette drawn at grey step `c`: BEGLOGO's at its last tick, faded toward grey 30
    /// by `zoomer2`'s step `c` (0 to 32; 0 is BEGLOGO's own). Classic takes the whole step and
    /// the integer `pal2` ([`fade::zoomer_classic`]); smooth the real step
    /// ([`FadeKind::Grey`]). Either fades entries 0–127 only.
    pub fn fade(&self, c: f64) -> PictureFade {
        let held = match self.timeline.at(Kind::Beg.last_tick() as f64, self.style) {
            LogoState::Picture { fade } => fade,
            LogoState::Jelly { .. } => unreachable!("BEGLOGO is a picture"),
        };
        let c = if c.is_nan() { 0.0 } else { c.clamp(0.0, 32.0) };
        match held {
            _ if c == 0.0 => held,
            PictureFade::Classic(dac) => {
                PictureFade::Classic(fade::zoomer_classic(&dac, c.floor() as u32))
            }
            PictureFade::Smooth(_) => PictureFade::Smooth(FadeC {
                kind: FadeKind::Grey,
                c,
            }),
        }
    }

    /// Draws the picture at grey step `c` ([`TitlePicture::fade`]) over the whole of
    /// `target.view`, as BEGLOGO's pass draws it (a clearing pass). Its buffers are written
    /// with `queue.write_buffer`, so draw at most once per submitted encoder.
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        frame: &Framing,
        c: f64,
    ) {
        let state = LogoState::Picture { fade: self.fade(c) };
        self.pass.draw(gpu, enc, target, &state, frame);
    }

    /// How many times the picture enhancer has run (construction included): smooth decodes
    /// the picture again for each new grey step, as BEGLOGO does for each step of its fade.
    pub fn runs(&self) -> u32 {
        self.pass.runs()
    }
}

#[cfg(test)]
mod tests {
    use crate::fade::GREY_ENTRIES;
    use crate::picture;

    /// The title picture uses palette entries 1–79 (and its background, 1) only: all below 128,
    /// so `zoomer2`'s fade reaches every pixel and the "128–255 keep their colour" rule never
    /// applies to it. Replacement art has no palette and greys whole.
    #[test]
    fn every_title_pixel_is_in_the_fading_entries() {
        let title = picture::beglogo().unwrap();
        let max = title.pixels.iter().copied().max().unwrap();
        let min = title.pixels.iter().copied().min().unwrap();
        assert_eq!((min, max), (1, 79));
        assert!(usize::from(max) < GREY_ENTRIES);
        assert!(usize::from(title.background) < GREY_ENTRIES);
    }
}

//! JPLOGO's settled jelly picture, for the part after it: U2E starts with the picture JPLOGO
//! leaves on screen and whitens it by palette writes, 33 steps of `+2` on entries 1–253
//! (`U2E.C:285-296`; the port's `u2e.rs`, `U2e::fade_in_step`, over the screen and DAC JPLOGO
//! hands on), until it is a white column on black.
//!
//! [`JellyPicture`] is JPLOGO's own pass ([`LogoPass`]) and timeline, built exactly as
//! [`Logo::jplogo`](crate::Logo::jplogo) builds them (with the bundled replacement art, if
//! any), drawing JPLOGO's state at its last tick. At step 0 its frame is JPLOGO's last frame,
//! pixel for pixel; whatever JPLOGO draws (its pixels, its art, its backdrop, its framing in
//! any shape) this draws too.

use srr_core::{Framing, Style};
use srr_gpu::{Gpu, Target};

use crate::effect::picture_pass;
use crate::fade::WHITEN_STEPS;
use crate::pass::{self, LogoPass};
use crate::timeline::{Kind, Timeline};

/// JPLOGO's settled picture, in one style, under U2E's fade-in.
pub struct JellyPicture {
    style: Style,
    timeline: Timeline,
    pass: LogoPass,
}

impl JellyPicture {
    /// JPLOGO's pass for `style`: the strip uploaded, and in smooth the painting decoded
    /// through the enhancer (or the replacement art loaded) and the backdrop built, as
    /// JPLOGO's own construction.
    pub fn new(gpu: &Gpu, style: Style) -> JellyPicture {
        let (timeline, pass) = picture_pass(gpu, Kind::Jp, style);
        JellyPicture {
            style,
            timeline,
            pass,
        }
    }

    /// The fade-in's last step, 33. Every whitened entry is 63 from step 32 (smooth: from
    /// 31.5), so the picture is a white rectangle on black from there.
    pub const STEPS: u32 = WHITEN_STEPS;

    /// Draws JPLOGO's state at its last tick at fade-in step `n` (0 to 33, real; classic takes
    /// ⌊n⌋; 0 is JPLOGO's own frame) over the whole of `target.view`, as JPLOGO's pass draws it
    /// (a clearing pass; [`LogoPass::draw_whitened`]). Its buffers are written with
    /// `queue.write_buffer`, so draw at most once per submitted encoder.
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        frame: &Framing,
        n: f64,
    ) {
        let state = self.timeline.at(Kind::Jp.last_tick() as f64, self.style);
        self.pass.draw_whitened(gpu, enc, target, &state, frame, n);
    }

    /// The settled picture's rectangle in output pixels, `[x0, y0, x1, y1]` (y down), in
    /// `style`'s framing of a `frame`: where the picture is white from step 32
    /// ([`pass::jelly_rect`]). Needs no GPU.
    pub fn rect(frame: &Framing, style: Style) -> [f64; 4] {
        pass::jelly_rect(frame, style)
    }

    /// How many times the picture enhancer has run (construction included): smooth without art
    /// decodes the painting again for each new step, as BEGLOGO does for each step of its fade.
    pub fn runs(&self) -> u32 {
        self.pass.runs()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jelly::Jelly;
    use crate::picture::{self, HEIGHT, STRIP_BLACK, STRIP_BORDER, WIDTH};

    /// The settled screen (JPLOGO's last tick) shows index 0 around the picture and strip
    /// indices 1–58 (not 43 or 44), 64 and 65 inside it, in columns 68–252 of every row: all in
    /// the fade-in's entries 1–253, so the whole picture whitens and nothing else does.
    #[test]
    fn the_settled_screen_whitens_whole() {
        let strip = picture::jplogo_strip().unwrap();
        let screen = Jelly::new().classic_indices(&strip, Kind::Jp.last_tick());
        let mut used = [false; 256];
        for (i, &v) in screen.iter().enumerate() {
            let x = i % WIDTH;
            assert_eq!(
                v != 0,
                (68..=252).contains(&x),
                "pixel ({x}, {})",
                i / WIDTH
            );
            used[usize::from(v)] = true;
        }
        let inside: Vec<usize> = (1..256).filter(|&i| used[i]).collect();
        let want: Vec<usize> = (1..=58)
            .filter(|i| ![43, 44].contains(i))
            .chain([usize::from(STRIP_BLACK), usize::from(STRIP_BORDER)])
            .collect();
        assert_eq!(inside, want);
        assert_eq!(screen.len(), WIDTH * HEIGHT);
    }

    /// The rectangle is classic's columns 68–252 over all 400 rows at 4:3, where both framings
    /// are the original's screen; smooth centres it in a tall frame.
    #[test]
    fn the_rectangle_is_the_settled_picture() {
        let r = JellyPicture::rect(&Framing::new(1600, 1200), Style::Classic);
        for (got, want) in r.iter().zip([340.0, 0.0, 1265.0, 1200.0]) {
            assert!((got - want).abs() < 1e-3, "{r:?}");
        }
        let r = JellyPicture::rect(&Framing::new(1080, 1920), Style::Smooth);
        assert!((r[1] + r[3] - 1920.0).abs() < 1e-3, "{r:?}");
        assert!((r[0] + r[2] - 1080.0 - 2.0 * 0.5 * 1080.0 / 240.0).abs() < 1e-3);
    }
}

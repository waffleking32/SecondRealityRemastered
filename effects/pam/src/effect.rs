//! The whole PAM effect: tick `t` drawn by [`PamPass`] through the band's view
//! ([`landscape::band_transform`]), as a pure function of time. Classic steps
//! at whole ticks; smooth runs at continuous ticks. The part lasts 377 ticks:
//! the landscape hold (0–195), the flash and the explosion under the washes
//! (196–360), the closing white (361–376); past its end the white holds.

use srr_core::{Effect, Framing, Style, Time};
use srr_gpu::{Gpu, Target};

use crate::pass::PamPass;
pub use crate::timeline::DURATION_TICKS;

/// PAM remastered, in one style.
pub struct Pam {
    style: Style,
    pass: Option<PamPass>,
}

impl Pam {
    pub fn new(style: Style) -> Pam {
        Pam { style, pass: None }
    }

    pub fn style(&self) -> Style {
        self.style
    }

    /// Builds and uploads the pass (both landscapes, the frames and the
    /// enhanced background), once.
    fn ensure(&mut self, gpu: &Gpu) -> &mut PamPass {
        self.pass
            .get_or_insert_with(|| PamPass::new(gpu).expect("PAM's embedded assets decode"))
    }
}

/// Works with a target of any sample count: the pass draws single-sample into
/// the resolved `view`. `render` records and submits its own encoder.
impl Effect<Gpu> for Pam {
    fn prepare(&mut self, gpu: &Gpu, _frame: &Framing) {
        self.ensure(gpu);
    }

    fn render(&mut self, gpu: &Gpu, target: &Target, t: &Time, frame: &Framing) {
        let style = self.style;
        let xform = landscape::band_transform(frame);
        let pass = self.ensure(gpu);
        let mut enc = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("pam") });
        pass.draw(gpu, &mut enc, target, t.ticks(), style, xform);
        gpu.queue.submit([enc.finish()]);
    }

    fn duration(&self) -> Time {
        Time::from_ticks(DURATION_TICKS)
    }

    fn name(&self) -> &'static str {
        "pam"
    }
}

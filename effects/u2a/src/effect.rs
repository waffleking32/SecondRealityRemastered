//! The whole U2A effect: the state at time `t` ([`Timeline::at`]) drawn by
//! [`U2aPass`] through the band's view (`visu::objects::view_transform`,
//! which is `landscape::band_transform`), as a pure function of time. Classic
//! steps one state per whole tick; smooth runs at continuous ticks and fades
//! the last ships out. From tick 1,551 (the port's teardown) on, the bare
//! landscape holds; the part lasts 1,552 ticks.

use srr_core::{Effect, Framing, Style, Time};
use srr_gpu::{Gpu, Target};

use crate::pass::U2aPass;
use crate::timeline::{DURATION_TICKS, Timeline};

/// U2A remastered, in one style.
pub struct U2a {
    style: Style,
    built: Option<(Timeline, U2aPass)>,
}

impl U2a {
    pub fn new(style: Style) -> U2a {
        U2a { style, built: None }
    }

    pub fn style(&self) -> Style {
        self.style
    }

    /// Builds the timeline (the scene, its replay and poses) and the pass
    /// (the landscape canvas, the objects, the decals), once.
    fn ensure(&mut self, gpu: &Gpu) -> &mut (Timeline, U2aPass) {
        self.built.get_or_insert_with(|| {
            let tl = Timeline::new();
            let pass = U2aPass::new(gpu, &tl);
            (tl, pass)
        })
    }
}

/// Works with a target of any sample count: classic draws into the resolved
/// `view`, smooth into `msaa_view` (resolved) or `view`. `render` records and
/// submits its own encoder.
impl Effect<Gpu> for U2a {
    fn prepare(&mut self, gpu: &Gpu, _frame: &Framing) {
        self.ensure(gpu);
    }

    fn render(&mut self, gpu: &Gpu, target: &Target, t: &Time, frame: &Framing) {
        let style = self.style;
        let (tl, pass) = self.ensure(gpu);
        let state = tl.at(t.ticks(), style);
        let mut enc = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("u2a") });
        pass.draw(
            gpu,
            &mut enc,
            target,
            tl,
            &state,
            visu::objects::view_transform(frame),
        );
        gpu.queue.submit([enc.finish()]);
    }

    fn duration(&self) -> Time {
        Time::from_ticks(DURATION_TICKS)
    }

    fn name(&self) -> &'static str {
        "u2a"
    }
}
